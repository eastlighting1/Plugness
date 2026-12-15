# Plugness Node.js 바인딩 (`plugness`)

> 언어: [English](README.md) | **한국어** | [简体中文](README.zh-CN.md)

`plugness` 코어용 ESM + TypeScript 바인딩(`Node.js >= 20`)입니다. IPC로 동일한 Rust 코어를 호출하므로 정책 판정, 설정 검증, 스냅샷, 감사 기록이 CLI와 완전히 동일합니다.

## 사용 예시

```js
import { Plugness } from 'plugness';

const client = await Plugness.open('./my-project', {
  domain: 'default',
});

try {
  const validation = await client.validate();
  const plan = await client.plan({ host: 'codex' });
  console.log({ validation, plan });
} finally {
  await client.close();
}
```

## 제공 네임스페이스

`Plugness.open(root, options)`로 반환되는 `Plugness` 인스턴스는 다음을 제공합니다.
- 최상위 메서드: `validate`, `plan`, `apply`, `drift`, `run`, `resume`, `doctor`, `explain`, `diff`, `freeze`, `goldenVerify`, `convert`, `events`, `close`
- 하위 API: `reader`, `ir`, `live`, `control`, `approvals`, `ledger`, `tasks`, `hub`, `knowledge`, `watch`, `trail`, `cache`, `hook`, `extensions`, `backends`, `conformance`

타입 정의는 [`index.d.ts`](index.d.ts)에 있습니다. 전체 동작 의미는 [Plugness 문서](../../docs/ko/README.md)를 참고하세요.
