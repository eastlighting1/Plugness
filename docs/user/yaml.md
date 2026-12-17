# YAML 사용자 가이드

> 언어: [English](../en/yaml.md) | **한국어** | [简体中文](../zh-CN/yaml.md)

이 가이드는 `plugness-iac` YAML 프런트엔드와 `plugness` CLI로 설정을 작성하는 방법을 설명합니다. 설정 작성 수준 0–3은 보안 강제 수준 `L0`–`L3`과 별개입니다.

## 실행 준비

배포 bundle에는 `plugness`, `plugness-frontend-yaml`, `plugness-frontend-onto`가 모두 필요합니다. 실행 플랫폼과 실제 바이너리 SHA-256을 기록한 `frontends.lock`, 그리고 실행 시 확인할 호스트 계약인 호스트 manifest도 함께 준비합니다.

개발 빌드는 저장소 루트에서 수행합니다. 아래 명령을 실행하면 `dist/` 안에 새 bundle 디렉터리가 생성됩니다.

```powershell
python assemble.py
pwsh -File tools/release/build-m3-bundle.ps1 -Online -Out dist/my-current-bundle
```

이 명령은 세 바이너리와 실제 해시 기반 lock을 새 bundle 디렉터리에 구성하며, 기존 출력 디렉터리는 덮어쓰지 않습니다. 아래 `plugness` 명령은 해당 bundle의 실행 파일을 찾을 수 있는 환경에서 실행하세요. 실제 호스트의 G0 판정은 별도로 수행합니다.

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

새 디렉터리에서 `plugness init --preset readonly`를 실행해 기본 파일 계획을 생성할 수도 있습니다(생성되는 프로젝트 이름과 instructions는 위 예제와 다를 수 있습니다). 지원 프리셋은 `starter`, `readonly`, `code-worker`, `reviewer`, `net-closed`, `shield-basic`, `multi-agent` 총 7종입니다.

```sh
plugness pack lock
plugness validate
plugness fmt --check
```

`pack lock`은 프런트엔드가 반환한 번들 팩 해시를 코어가 `.plugness/packs.lock`에 기록합니다. `validate`는 설정과 코어 계약을 확인하며, 실제 Claude·Codex 설치 여부나 특정 OS 강제 통과 판정은 별도로 확인해야 합니다.

## 수준 1: 필요한 값만 바꾸기

Blueprint의 `spec`에 `class: standard`, `tools: [Read]`, `fence: {fs: read_only, shell: "off"}`처럼 필요한 값만 명시합니다. 팩 값 위에 프로젝트 값이 적용되며, 일반 배열은 통째로 교체되고 지원되는 배열 필드는 `$append`와 `$prepend`로 항목을 추가할 수 있습니다. Policy 규칙의 순서와 집합의 중복 제거는 서로 다른 규칙으로 동작합니다.

`instructions: file://instructions.md`처럼 작성하면 프로젝트 루트 안의 파일을 읽어 IR에 넣습니다(환경 변수 보간이나 네트워크 fetch는 하지 않습니다). `file://`로 시작하는 일반 문자열이 필요하면 literal block을 사용하세요.

```yaml
instructions: |-
  file:// is part of this instruction, not a file to open.
```

`plugness schema export`를 실행하면 `.plugness/schema/`에 에디터용 JSON Schema를 출력합니다. 이 스키마는 코어 필드와 YAML 표면 문법을 함께 설명하며 원격 `$ref`를 사용하지 않습니다.

## 수준 2: 규칙과 별도 리소스

`Policy`, `Shield`, `Check`, `Budget` 등은 각각 `.plugness/policies/`, `.plugness/shields/`, `.plugness/checks/`, `.plugness/budgets/`에 두고 Blueprint에서 이름으로 참조합니다. 모든 리소스에는 `apiVersion`, `kind`, `metadata.name`, `spec`이 필요합니다.

YAML `rules:` 축약 문법은 대상 Blueprint의 유효 설정을 확장합니다. 적용 순서, 생성 이름 충돌, 참조 오류를 검사한 뒤 일반 IR 리소스로 전개됩니다. 전개 결과는 `plugness explain --compile`로, 개별 오류 코드는 `plugness explain PLG-3104`처럼 조회할 수 있습니다. 명시적 Policy의 `match`와 `rules:` 축약의 `when`은 서로 다른 문법입니다.

## 수준 3: 검토·고정·변환

```sh
plugness fmt --check
plugness fmt --yes
plugness migrate --to plugness/v1alpha1
plugness freeze
plugness golden verify <golden-id>
plugness convert --to onto --out converted-onto
```

포매터(`fmt`)는 주석을 유지하면서 키 순서, 인용, 들여쓰기, 줄바꿈을 정리합니다. 프런트엔드는 변경된 전체 텍스트만 반환하고, 실제 쓰기와 백업·확인은 코어가 담당합니다. `migrate`는 현재 단일 버전에서 빈 계획을 반환하며, 지원하지 않는 과거 버전을 변환한 것처럼 처리하지 않습니다(쓰기 옵션은 `--write --yes`입니다).

`freeze`는 설정 스냅샷과 재현 입력을 묶고, `golden verify`는 저장된 자료를 검증합니다. `convert`는 대상 프런트엔드의 export를 호출한 뒤 다시 컴파일한 스냅샷이 일치하는지 확인합니다. 반환 경로는 프로젝트 내부로 제한되며 프런트엔드가 직접 파일을 쓰거나 외부 경로에 배포하지 않습니다.

실제 적용 전에는 `plugness plan --host codex` 등 준비된 호스트의 plan을 먼저 검토하세요. `apply`, 실행 launcher, 실제 강제 수준 판정에는 해당 호스트의 설치·버전·probe 증거가 필요하며, 문서 예제와 로컬 합성 호스트 테스트는 실제 호스트 승인 근거가 아닙니다.

## 검증 범위와 제한

7개 프리셋에 대해 YAML과 Ontology 왕복 변환 및 스냅샷 ID 비교 자동화를 유지합니다. 15종 리소스의 조건, list, map, value object, JsonText, 빈 컬렉션을 포함한 왕복과 코어 경유 `fmt` 확인·백업·멱등성, `freeze`/`verify`, export 재컴파일 테스트도 함께 검증합니다.

- 파서·로더 제한: YAML 파일당 1 MiB, 프로젝트 입력 16 MiB, 최대 파일 1,024개, IR 리소스 2,048개.
- 금지 구문: anchor(`&`), alias(`*`), merge key(`<<`), 임의 tag, 중복 key.
- `default_domain` 키를 생략하면 단일 Domain을 기본값으로 도출합니다. 기본 Domain이 없어야 하면 YAML에서 `default_domain: null`을 명시하세요. 이 작성 전용 표시는 IR에서 제거되며 headless 호출의 기본값 부재를 보존하고, 유효 IR 변환에서도 같은 표현을 사용합니다.
- 실제 호스트 G0, 실제 L2/L3 강제, 원격 CI 및 서명 배포 검증은 로컬 테스트 결과와 구분합니다.
