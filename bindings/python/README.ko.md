# Plugness Python 바인딩 (`plugness`)

> 언어: [English](README.md) | **한국어** | [简体中文](README.zh-CN.md)

`plugness` 코어용 경량 비동기(및 동기 래퍼) IPC 클라이언트(`Python >= 3.11`)입니다. 모든 정책 판정, 스키마 검증, 스냅샷, 감사 기록은 Rust 코어에서 수행됩니다.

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

`plugness-core` 0.1.5의 `readonly` 프리셋에서는 `validate`가 성공해도 `plan`이 `PLG-6013`을 보고할 수 있습니다. `limits/operator-deny-bash` 규칙은 Bash가 제공하지 않는 `argv`를 검사하므로 이 규칙으로 Bash 실행을 차단할 수 없습니다. 이후 버전에서는 수정되었습니다.

동기 진입점은 `plugness.open_sync(root, ...)`로 사용할 수 있습니다.

## 패키징 및 문서

- 빌드 진입점: [`pyproject.toml`](plugness/pyproject.toml) (`setuptools>=77`)
- 전체 문서: [Plugness 문서 (한국어)](../../docs/ko/README.md)
