from __future__ import annotations

import asyncio
import os
import tempfile
import uuid
import wave
from pathlib import Path
from typing import Optional

from fastapi import FastAPI, HTTPException
from fastapi.responses import Response
from pydantic import BaseModel, Field, ValidationError

from mlx_audio.tts.utils import load_model
from mlx_audio.tts.generate import generate_audio

MODEL_ID = os.getenv("TTS_MODEL", "mlx-community/Qwen3-TTS-12Hz-0.6B-CustomVoice-4bit")
HOST = os.getenv("HOST", "0.0.0.0")
PORT = int(os.getenv("PORT", "8001"))
VOICE = os.getenv("TTS_VOICE", "serena")
LANGUAGE = os.getenv("TTS_LANGUAGE", "zh")
MAX_TOKENS = int(os.getenv("TTS_MAX_TOKENS", "4096"))
TEMPERATURE = float(os.getenv("TTS_TEMPERATURE", "0.8"))

_model = None
_lock = asyncio.Lock()

app = FastAPI(title="Local TTS Service", version="1.0.0")


class TTSRequest(BaseModel):
    model: Optional[str] = None
    text: str = Field(..., min_length=1)
    voice: Optional[str] = VOICE
    language: Optional[str] = LANGUAGE
    max_tokens: Optional[int] = MAX_TOKENS
    temperature: Optional[float] = TEMPERATURE
    response_format: Optional[str] = "pcm"


def get_model():
    global _model
    if _model is None:
        _model = load_model(MODEL_ID)
    return _model


def find_audio(prefix: str) -> Path:
    matches = list(Path(prefix).parent.glob(f"{prefix}*.wav"))
    if not matches:
        matches = list(Path(prefix).parent.glob(f"{prefix}*"))
    if not matches:
        raise HTTPException(status_code=500, detail="No audio file generated")
    return max(matches, key=lambda p: p.stat().st_mtime)


def audio_from_wav(path: Path) -> tuple[bytes, int]:
    with wave.open(str(path), "rb") as wav:
        return wav.readframes(wav.getnframes()), wav.getframerate()


@app.get("/health")
async def health() -> dict:
    return {"status": "ok"}


@app.post("/v1/audio/speech")
async def speech(req: TTSRequest):
    async with _lock:
        try:
            model = get_model()
        except Exception as exc:
            raise HTTPException(status_code=500, detail=f"Failed to load model: {exc}")

        # 请求结束自动删除临时目录，避免 /tmp 被 wav 文件撑爆
        with tempfile.TemporaryDirectory(prefix="tts_") as tmp_dir:
            prefix = str(Path(tmp_dir) / f"out_{uuid.uuid4().hex}")

            try:
                generate_audio(
                    model=model,
                    text=req.text,
                    voice=req.voice or VOICE,
                    language=req.language or LANGUAGE,
                    file_prefix=prefix,
                    max_tokens=req.max_tokens or MAX_TOKENS,
                    temperature=req.temperature if req.temperature is not None else TEMPERATURE,
                )
                audio_path = find_audio(prefix)

                # 统一读进内存返回，临时目录可安全删除（本项目只走 pcm）
                data, sample_rate = audio_from_wav(audio_path)
            except ValidationError as exc:
                raise HTTPException(status_code=422, detail=exc.errors())
            except HTTPException:
                raise
            except Exception as exc:
                raise HTTPException(status_code=500, detail=str(exc))

        fmt = (req.response_format or "pcm").lower()
        if fmt == "wav":
            # wav 格式在内存里补上 44 字节头，避免依赖已删除的临时文件
            import io

            buf = io.BytesIO()
            with wave.open(buf, "wb") as wav:
                wav.setnchannels(1)
                wav.setsampwidth(2)
                wav.setframerate(sample_rate)
                wav.writeframes(data)
            return Response(content=buf.getvalue(), media_type="audio/wav")
        return Response(
            content=data,
            media_type="application/octet-stream",
            headers={"x-audio-sample-rate": str(sample_rate)},
        )


if __name__ == "__main__":
    import uvicorn

    uvicorn.run(app, host=HOST, port=PORT)
