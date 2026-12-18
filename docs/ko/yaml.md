# YAML 사용자 가이드

> 언어 : [English](../en/yaml.md) | **한국어** | [简体中文](../zh-CN/yaml.md)

`plugness-iac`는 프로젝트의 Strict YAML 파일을 파싱하고 팩·계층 병합을 거쳐 Plugness 코어가 실행하는 공통 정규 IR로 변환하는 프런트엔드입니다. 이 가이드는 설정 작성 수준 0부터 3까지 단계별로 다룹니다.

```mermaid
flowchart LR
  Y["YAML 파일 (plugness.yaml, .plugness/)"] --> P["Strict 파서"]
  P --> M["팩 및 계층 병합"]
  M --> R["rules 축약 전개"]
  R --> IR["공통 정규 IR"]
```

여기서 다루는 수준 0–3은 설정의 복잡도 단계이며, 보안 강제 수준인 L0–L3과는 별개입니다. 자동 테스트가 직접 컴파일해 검증하는 실행 가능 원문은 [docs/user/yaml.md](../user/yaml.md)에 있습니다.

## 시작하기 전에

코어와 YAML 프런트엔드를 함께 설치하세요(온톨로지 변환까지 쓸 때는 `plugness` 통합 패키지를 설치합니다).

```sh
# Python (uv)
uv add "plugness-core[iac]"
# 양방향 변환 포함: uv add plugness

# Node.js (npm)
npm i plugness-core plugness-iac
# 양방향 변환 포함: npm i plugness
```

프로젝트 로컬로 설치했다면 아래 명령 앞에 `uv run`이나 `npx`를 붙여 실행합니다. 소스에서 직접 빌드해야 하는 기여자는 [릴리스 및 검증 절차](release.md)를 참고하세요.

## 수준 0 : 프리셋이나 최소 파일로 시작하기

가장 빠른 방법은 7개 기본 프리셋 중 하나로 새 디렉터리를 초기화하는 것입니다. 아래 명령을 실행하면 `plugness.yaml`, 기본 Blueprint, 팩 잠금 파일이 자동으로 준비됩니다.

```sh
plugness init --frontend yaml --preset readonly
plugness pack lock
plugness validate
plugness fmt --yes
plugness fmt --check
```

직접 두 파일만 작성해서 시작할 수도 있습니다. 먼저 프로젝트 루트에 `plugness.yaml`을 만듭니다.

```yaml
apiVersion: plugness/v1alpha1
kind: Project
metadata:
  name: guide
spec:
  use: [plugness:pack/starter@1]
```

다음으로 `.plugness/blueprints/worker.yaml`에 Agent 역할을 선언합니다.

```yaml
apiVersion: plugness/v1alpha1
kind: Blueprint
metadata:
  name: worker
spec:
  use: [plugness:pack/readonly@1]
  instructions: Read the project and report findings.
```

`validate`는 스키마와 코어 계약만 검사합니다. 실제 호스트 설치 여부와 강제 수준은 `plan`과 `doctor --probe`로 따로 확인해야 합니다. `.plugness/packs.lock` 파일은 코어가 직접 관리합니다.

## 수준 1 : 필요한 값만 덮어쓰기

팩이 제공하는 기본값을 그대로 쓰지 않고, `Blueprint.spec`에 바꿀 항목만 선택해 덮어쓸 수 있습니다. 프로젝트 설정이 팩 설정 위에 적용되며, 일반 배열은 통째로 교체됩니다.

- **목록 항목 추가** : 지원하는 목록 필드에서는 `$append`와 `$prepend`로 기존 항목의 앞뒤에 값을 추가합니다.
- **규칙 평가 순서** : Policy 규칙은 선언한 순서대로 평가되므로, 앞선 `deny`를 뒤의 규칙이 되돌릴 수 없습니다.
- **외부 지시문 불러오기** : `instructions: file://instructions.md`처럼 작성하면 프로젝트 루트 안의 파일을 읽어 IR에 넣습니다. `file://`로 시작하는 일반 문자열이 필요하면 리터럴 블록(`|-`)을 사용하세요.

에디터 자동 완성이 필요하거나 알 수 없는 필드 오류를 확인할 때는 아래 명령을 사용합니다.

```sh
# 원격 참조 없는 로컬 JSON Schema를 .plugness/schema/에 내보내기
plugness schema export

# 개별 오류 코드와 수정 힌트 조회
plugness explain PLG-3104
```

## 수준 2 : Policy, 운영 리소스, `rules:` 축약 문법

Policy, Shield, Check, Budget, Egress, Routes, Operations, Watch 리소스는 각각 `.plugness/<kind>/` 폴더에 두고 `metadata.name`으로 참조합니다. 모든 리소스 파일에는 `apiVersion`, `kind`, `metadata.name`, `spec`이 필요합니다.

아래는 `Bash` 도구로 `curl`을 실행하는 호출을 차단하는 `.plugness/policies/no-curl.yaml` 예시입니다.

```yaml
apiVersion: plugness/v1alpha1
kind: Policy
metadata: {name: no-curl}
spec:
  rules:
    - id: block-curl
      tool: Bash
      match: {argv: [curl, "**"]}
      decide: deny
      reason: Network access is not part of this task.
```

짧은 규칙을 빠르게 쓰고 싶다면 YAML `rules:` 축약 문법을 사용할 수 있습니다. 축약 문법은 결정론적으로 일반 IR 리소스로 전개되며, 전개 결과는 `plugness explain --compile`로 확인할 수 있습니다.

명시적 Policy의 `match`와 `rules:` 축약의 `when`은 서로 다른 문법이니 구분해 사용하세요.

## 수준 3 : 포맷, 고정, 검증 및 변환

설정이 커지거나 배포 준비가 끝나면 포맷 정리, 불변 이미지 고정, 온톨로지 변환을 차례로 활용할 수 있습니다.

```sh
# 주석을 유지하면서 키 순서·들여쓰기 점검 및 적용
plugness fmt --check
plugness fmt --yes

# 현재 설정을 Golden Image로 고정 및 드리프트 검증
plugness freeze
plugness golden verify <golden-id>
plugness diff <golden-id-a> <golden-id-b>

# YAML 프로젝트를 온톨로지 프로젝트로 변환
plugness convert --to onto --out converted-onto
```

- **포맷과 마이그레이션** : `fmt --yes`는 코어가 백업을 남기고 파일을 정리합니다. 스키마 버전을 올릴 때는 `plugness migrate --to plugness/v1alpha1`을 사용합니다.
- **Golden Image 검증** : `freeze`는 해석된 IR, 팩 내용, lock 기록, 호스트 manifest 버전을 하나로 묶습니다. `golden verify`는 일치하면 종료 코드 `0`, 소스 드리프트가 있으면 `10`을 반환합니다.
- **형식 변환** : `convert --to onto`는 공통 IR을 거쳐 온톨로지 파일을 생성한 뒤, 다시 컴파일해 스냅샷이 일치할 때만 `roundtrip_verified`를 보고합니다.

호스트에 적용하기 전에는 반드시 계획과 실측을 먼저 검토하세요.

```sh
plugness plan --host codex
plugness doctor --probe --host codex
plugness apply --host codex --yes
```

## Strict YAML 제약 사항

결정론적 파싱과 제한된 메모리 사용을 보장하기 위해 `plugness-iac`은 다음 제한을 강제합니다.

- **크기 및 개수 상한** : 파일당 1 MiB, 프로젝트 전체 16 MiB, 최대 파일 1,024개, IR 리소스 2,048개까지 허용합니다.
- **금지 구문** : 모호하거나 동적인 YAML 구문인 anchor(`&`), alias(`*`), merge key(`<<`), 임의 tag, 중복 key는 모두 거부합니다.
- **기본 Domain 처리** : `Project.spec.default_domain`을 생략하면 단일 Domain이 기본값으로 자동 설정됩니다. 기본 Domain을 두지 않으려면 `default_domain: null`을 명시하세요.

## 다음 단계

- 7개 기본 프리셋과 Codex 적용 방법 : [프리셋과 예제](presets.md)
- 문법 규칙 및 계층 병합 상세 : [YAML 문법과 병합](https://github.com/eastlighting1/Plugness-IaC/blob/main/docs/ko/syntax-and-merge.md)
- `plugness-iac` 저장소 전체 문서 : [Plugness-IaC README](https://github.com/eastlighting1/Plugness-IaC/blob/main/README.ko.md)
