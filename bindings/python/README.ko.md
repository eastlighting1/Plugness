# Plugness Python 바인딩 (`plugness`)

> 언어 : [English](README.md) | **한국어** | [简体中文](README.zh-CN.md)

`plugness` 코어용 비동기(동기 래퍼 포함) IPC 클라이언트(`Python >= 3.11`)입니다. 정책 판정, 스키마 검증, 스냅샷, 감사 기록을 모두 CLI와 동일한 Rust 코어에서 처리합니다.

## 설치

```sh
# 코어 + YAML·온톨로지 프런트엔드
uv add plugness
# 또는: pip install plugness

# 코어 전용 (Direct JSON IR)
uv add plugness-core
```

## 사용 예시

```python
import asyncio
import plugness

async def main():
    client = await plugness.open("./my-project", domain="default")
    try:
        validation = await client.validate()
        print(validation)
    finally:
        await client.close()

asyncio.run(main())
```

동기 코드에서는 `plugness.open_sync("./my-project", domain="default")`로 열 수 있습니다.

### 환경 변수

- `PLUGNESS_CHECK_EXECUTABLES` : `check-executables.lock` 파일의 절대 경로입니다. Output Check에서 `commands`를 사용하려면 클라이언트를 열기 전에 이 변수를 설정해야 합니다. 지정하지 않으면 해당 검사가 거부됩니다.

## 패키징 및 문서

- 빌드 진입점 : [`plugness/pyproject.toml`](plugness/pyproject.toml) (`setuptools>=77`)
- 전체 문서 : [Plugness 문서 (한국어)](../../docs/ko/README.md)
