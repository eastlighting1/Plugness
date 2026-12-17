# Plugness Node.js 바인딩 (`plugness`)

> 언어 : [English](README.md) | **한국어** | [简体中文](README.zh-CN.md)

`plugness` 코어용 ESM + TypeScript 클라이언트(`Node.js >= 20`)입니다. IPC로 동일한 Rust 코어를 호출하므로 정책 판정, 설정 검증, 스냅샷, 감사 기록이 CLI와 똑같이 동작합니다.

## 설치

```sh
# 코어 + YAML·온톨로지 프런트엔드
npm i plugness

# 코어 전용 (Direct JSON IR)
npm i plugness-core
```

## 사용 예시

```js
import { Plugness } from 'plugness';

const client = await Plugness.open('./my-project', {
  domain: 'default',
});

try {
  const validation = await client.validate();
  console.log({ validation });
} finally {
  await client.close();
}
```

### 환경 변수

- `PLUGNESS_CHECK_EXECUTABLES` : `check-executables.lock` 파일의 절대 경로입니다. Output Check에서 `commands`를 사용하려면 `Plugness.open`이나 CLI를 실행하기 전에 이 변수를 설정해야 합니다. 지정하지 않으면 해당 검사가 거부됩니다.

## API 구성

`Plugness.open(root, options)`가 반환하는 `Plugness` 인스턴스는 다음 기능을 제공합니다.

- **최상위 메서드** : `validate`, `plan`, `apply`, `drift`, `run`, `resume`, `doctor`, `explain`, `diff`, `freeze`, `goldenVerify`, `convert`, `events`, `close`
- **하위 API** : `reader`, `ir`, `live`, `control`, `approvals`, `ledger`, `tasks`, `hub`, `knowledge`, `watch`, `trail`, `cache`, `hook`, `extensions`, `backends`, `conformance`

TypeScript 타입 정의는 [`index.d.ts`](index.d.ts)에 있습니다. 각 기능의 상세 동작은 [Plugness 문서](../../docs/ko/README.md)를 참고하세요.
