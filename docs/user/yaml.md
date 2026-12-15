# YAML 사용자 가이드

> 언어: [English](../en/yaml.md) | **한국어** | [简体中文](../zh-CN/yaml.md)

이 가이드는 `plugness-iac` YAML frontend와 `plugness` CLI의 설정 작성 방법을 설명합니다. 설정 작성 수준 0~3은 보안 강제 수준 `L0`~`L3`과 별개입니다.

## 실행 준비

배포 bundle에는 `plugness`, `plugness-frontend-yaml`, `plugness-frontend-onto`가 모두 필요합니다. 실행 플랫폼과 실제 바이너리 SHA-256을 기록한 `frontends.lock`, 호스트 manifest도 함께 준비합니다. 호스트 manifest는 실행 시 확인할 호스트 계약입니다.

개발 빌드는 저장소 루트에서 수행합니다. 아래 명령은 `dist/` 안에 산출물을 만듭니다.

```powershell
python assemble.py
pwsh -File tools/release/build-m3-bundle.ps1 -Online -Out dist/my-current-bundle
```

이 명령은 세 바이너리와 실제 해시 기반 lock을 새 bundle 디렉터리에 생성합니다. 기존 출력 디렉터리는 덮어쓰지 않습니다. 아래 `plugness` 명령은 해당 bundle의 실행 파일을 찾을 수 있는 환경에서 사용합니다. 실제 호스트의 G0 판정은 별도로 수행합니다.

## 수준 0: 두 파일로 시작

프로젝트 디렉터리에 다음 두 파일을 둡니다.

`plugness.yaml`:

<!-- runnable: plugness.yaml -->
```yaml
apiVersion: plugness/v1alpha1
kind: Project
metadata:
  name: guide
spec:
  use: [plugness:pack/starter@1]
```

`.plugness/blueprints/worker.yaml`:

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

또는 새 디렉터리에서 `plugness init --preset readonly`로 기본 파일 계획을 생성할 수 있습니다. 생성 결과의 프로젝트 이름과 instructions는 위 예제와 다를 수 있습니다. `starter`, `readonly`, `code-worker`, `reviewer`, `net-closed`, `shield-basic`, `multi-agent`를 지원합니다.

```text
plugness validate
plugness pack lock
plugness fmt --check
```

`validate`는 설정과 core 계약을 확인합니다. 실제 Claude/Codex가 설치되어 있거나 특정 OS 강제를 통과했다는 판정은 별도입니다. `pack lock`은 frontend가 반환한 번들 pack 해시를 core가 기록합니다.

## 수준 1: 필요한 값만 바꾸기

Blueprint의 `spec`에 `class: standard`, `tools: [Read]`, `fence: {fs: read_only, shell: "off"}`처럼 값을 명시합니다. pack 값 위에 프로젝트 값이 적용됩니다. 일반 배열은 교체되고, 지원되는 배열 필드는 `$append`와 `$prepend`로 추가할 수 있습니다. Policy 규칙의 순서와 집합의 중복 제거는 서로 다른 규칙입니다.

`instructions: file://instructions.md`는 프로젝트 루트 안의 파일을 읽어 IR에 넣습니다. 환경변수 보간이나 네트워크 fetch는 하지 않습니다. `file://`로 시작하는 글 자체가 필요하면 literal block을 사용합니다.

```yaml
instructions: |-
  file:// is part of this instruction, not a file to open.
```

`plugness schema export`는 `.plugness/schema/`에 editor schema를 씁니다. JSON Schema는 core 필드와 YAML 표면 문법을 함께 설명하며 원격 `$ref`를 사용하지 않습니다.

## 수준 2: 규칙과 별도 리소스

Policy, Shield, Check, Budget 등을 각각 `.plugness/policies/`, `.plugness/shields/`, `.plugness/checks/`, `.plugness/budgets/`에 두고 Blueprint에서 이름으로 참조합니다. 모든 리소스에는 `apiVersion`, `kind`, `metadata.name`, `spec`이 필요합니다.

YAML `rules:` shorthand는 대상 Blueprint의 유효 설정을 확장합니다. 적용 순서, 생성 이름 충돌, 참조 오류를 확인한 뒤 일반 IR 리소스가 됩니다. 확장 결과는 `plugness explain --compile`로 확인합니다. 오류 코드는 `plugness explain PLG-3104`처럼 조회합니다. 명시적 Policy의 `match`와 `rules:` shorthand의 `when`은 서로 다른 문법입니다.

## 수준 3: 검토·고정·변환

```text
plugness fmt --check
plugness fmt --yes
plugness migrate --to plugness/v1alpha1
plugness freeze
plugness golden verify <golden-id>
plugness convert --to onto --out converted-onto
```

formatter는 주석을 유지하면서 키 순서, 인용, 들여쓰기, 줄바꿈을 정리합니다. frontend는 변경된 전체 텍스트만 반환하며, 실제 쓰기와 백업·확인은 core가 담당합니다. `migrate`는 현재 단일 버전에서 빈 계획을 반환합니다. 지원하지 않는 과거 버전을 변환한 것처럼 처리하지 않습니다. 쓰기 옵션은 `--write --yes`입니다.

freeze는 설정 snapshot과 재현 입력을 묶습니다. golden verify는 저장된 자료를 검증합니다. convert는 대상 frontend의 export를 호출하고 다시 컴파일한 snapshot이 같은지 확인합니다. 반환 경로는 프로젝트 내부로 제한되며 frontend가 직접 파일을 쓰거나 외부 경로에 배포하지 않습니다.

실제 적용 전에 `plugness plan --host codex` 또는 준비된 호스트의 plan을 검토합니다. `apply`, 실행 launcher, 실제 강제 수준 판정에는 해당 호스트 설치·버전·probe 증거가 필요합니다. 문서 예제와 로컬 합성 host 테스트는 실제 호스트 승인 근거가 아닙니다.

## 검증 범위와 제한

일곱 preset을 제공하며, YAML ↔ ontology 왕복과 snapshot ID 비교용 자동화가 있습니다. 현재 변경분의 실행 결과는 tracking의 후보별 보고서를 확인하세요. 15종 리소스의 조건, list, map, value object, JsonText, 빈 컬렉션을 포함한 왕복도 확인했습니다. core 경유 fmt 확인·백업·멱등성, freeze/verify, export 재컴파일 테스트가 별도로 있습니다.

YAML 파일당 1 MiB, 프로젝트 입력 16 MiB, 최대 파일 1,024개와 IR 리소스 2,048개 등 parser/loader 제한이 적용됩니다. anchors, aliases, merge keys, 임의 tags와 중복 key는 허용하지 않습니다.

`default_domain` 키를 생략하면 단일 Domain을 기본값으로 도출합니다. 기본 Domain이 없어야 하면 YAML에서 `default_domain: null`을 명시하세요. 이 authoring 전용 표시는 IR에서 제거되며 headless 호출의 기본값 부재를 보존합니다. 유효 IR 변환도 같은 표현을 사용합니다. 이 추가 변경은 검증을 다음 단계로 미룬 상태입니다. 실제 호스트 G0, 실제 L2/L3 강제, 원격 CI·서명 배포 검증은 로컬 테스트 결과와 구분합니다.
