# YAML 사용자 가이드

> 언어 : [English](../en/yaml.md) | **한국어** | [简体中文](../zh-CN/yaml.md)

이 가이드는 `plugness-iac` YAML 프런트엔드와 `plugness` CLI로 설정을 작성하는 방법을 설명합니다. 설정 작성 수준 0–3은 보안 강제 수준 L0–L3과 별개입니다.

## 실행 준비

코어와 YAML 프런트엔드를 설치합니다(온톨로지 변환까지 함께 쓰려면 `plugness` 패키지를 설치하세요).

```sh
# Python (uv)
uv add "plugness-core[iac]"

# Node.js (npm)
npm i plugness-core plugness-iac
```

프로젝트 로컬로 설치했다면 아래 명령 앞에 `uv run`이나 `npx`를 붙여 실행합니다. 소스에서 직접 빌드하는 절차는 [릴리스 및 검증 절차](../ko/release.md)를 참고하세요.

## 수준 0 : 두 파일로 시작하기

프로젝트 디렉터리에 다음 두 파일을 둡니다. 먼저 프로젝트 루트에 `plugness.yaml`을 만듭니다.

<!-- runnable: plugness.yaml -->
```yaml
apiVersion: plugness/v1alpha1
kind: Project
metadata:
  name: guide
spec:
  use: [plugness:pack/starter@1]
```

다음으로 `.plugness/blueprints/worker.yaml`에 Agent 역할을 선언합니다.

<!-- runnable: .plugness/blueprints/worker.yaml -->
```yaml
apiVersion: plugness/v1alpha1
kind: Blueprint
metadata:
  name: worker
spec:
  use: [plugness:pack/readonly@1]
  instructions: Read the project and report findings.
```

직접 파일을 만드는 대신 새 디렉터리에서 `plugness init --frontend yaml --preset readonly`를 실행해 기본 파일 계획을 생성할 수도 있습니다. 지원 프리셋은 `starter`, `readonly`, `code-worker`, `reviewer`, `net-closed`, `shield-basic`, `multi-agent` 총 7종입니다.

```sh
plugness pack lock
plugness validate
plugness fmt --check
```

`pack lock`은 프런트엔드가 반환한 번들 팩 해시를 코어가 `.plugness/packs.lock`에 기록합니다. `validate`는 설정과 코어 계약을 확인하며, 실제 호스트 설치 여부나 OS 강제 통과 판정은 `plan`과 `doctor --probe`로 따로 확인해야 합니다.

## 수준 1 : 필요한 값만 바꾸기

Blueprint의 `spec`에 `class: standard`, `tools: [Read]`, `fence: {fs: read_only, shell: "off"}`처럼 필요한 값만 명시합니다. 팩 값 위에 프로젝트 값이 적용되며, 일반 배열은 통째로 교체되고 지원되는 배열 필드는 `$append`와 `$prepend`로 항목을 추가할 수 있습니다. Policy 규칙의 순서와 집합의 중복 제거는 서로 다른 규칙으로 동작합니다.

`instructions: file://instructions.md`처럼 작성하면 환경 변수 보간이나 네트워크 요청 없이 프로젝트 루트 안의 파일을 읽어 IR에 넣습니다. `file://`로 시작하는 일반 문자열이 필요하면 리터럴 블록(`|-`)을 사용하세요.

```yaml
instructions: |-
  file:// is part of this instruction, not a file to open.
```

에디터 자동 완성이 필요하면 `plugness schema export`로 `.plugness/schema/`에 원격 `$ref` 없는 JSON Schema를 내보낼 수 있습니다.

## 수준 2 : 규칙과 별도 리소스

Policy, Shield, Check, Budget 등은 각각 `.plugness/policies/`, `.plugness/shields/`, `.plugness/checks/`, `.plugness/budgets/`에 두고 Blueprint에서 이름으로 참조합니다. 모든 리소스에는 `apiVersion`, `kind`, `metadata.name`, `spec`이 필요합니다.

YAML `rules:` 축약 문법은 적용 순서, 생성 이름 충돌, 참조 오류를 검사한 뒤 일반 IR 리소스로 전개됩니다. 전개 결과와 개별 오류 코드는 아래 명령으로 조회합니다. 명시적 Policy의 `match`와 `rules:` 축약의 `when`은 서로 다른 문법이니 구분해 사용하세요.

```sh
plugness explain --compile
plugness explain PLG-3104
```

## 수준 3 : 검토·고정·변환

```sh
plugness fmt --check
plugness fmt --yes
plugness migrate --to plugness/v1alpha1
plugness freeze
plugness golden verify <golden-id>
plugness convert --to onto --out converted-onto
```

- **포맷과 마이그레이션** : `fmt`는 주석을 유지하면서 키 순서, 인용, 들여쓰기, 줄바꿈을 정리하며 실제 쓰기와 백업은 `fmt --yes` 시 코어가 담당합니다. `migrate`는 현재 단일 버전에서 빈 계획을 반환하며 쓰기 옵션은 `--write --yes`입니다.
- **고정과 변환** : `freeze`는 설정 스냅샷과 재현 입력을 묶고, `golden verify`는 저장된 자료를 검증합니다. `convert`는 대상 프런트엔드의 export를 호출한 뒤 다시 컴파일한 스냅샷이 일치하는지 확인합니다.
- **호스트 적용 전 검토** : 실제 적용 전에는 `plugness plan --host codex` 등 준비된 호스트의 계획을 먼저 검토하세요. 문서 예제와 로컬 합성 호스트 테스트는 실제 호스트 승인 근거가 아닙니다.

## 검증 범위와 제한

7개 프리셋에 대해 YAML과 Ontology 왕복 변환 및 스냅샷 ID 비교 자동화를 유지합니다. 15종 리소스의 조건, 목록, 맵, 값 객체, JsonText, 빈 컬렉션 왕복과 `fmt`, `freeze`/`verify`, export 재컴파일 테스트도 함께 검증합니다.

- **파서·로더 제한** : YAML 파일당 1 MiB, 프로젝트 입력 16 MiB, 최대 파일 1,024개, IR 리소스 2,048개까지 허용합니다.
- **금지 구문** : anchor(`&`), alias(`*`), merge key(`<<`), 임의 tag, 중복 key는 모두 거부합니다.
- **기본 Domain 처리** : `default_domain` 키를 생략하면 단일 Domain을 기본값으로 도출합니다. 기본 Domain이 없어야 하면 `default_domain: null`을 명시하세요.
- **검증 경계** : 실제 호스트 G0, 실제 L2/L3 강제, 원격 CI 및 서명 배포 검증은 로컬 테스트 결과와 구분합니다.

## 다음 단계

- 7개 기본 프리셋과 Codex 적용 방법 : [프리셋과 예제](../ko/presets.md)
- Ontology 표기법 가이드 : [Ontology 사용자 가이드](ontology.md)
- 전체 명령과 스키마 조회 : [CLI·스키마 레퍼런스](../reference/cli-and-schema.md)
