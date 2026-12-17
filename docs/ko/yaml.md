# YAML 사용자 가이드

> 언어: [English](../en/yaml.md) | **한국어** | [简体中文](../zh-CN/yaml.md)

이 가이드는 YAML 프런트엔드(`plugness-iac`)와 `plugness` CLI로 설정을 작성하는 방법을 설명합니다. 여기서 다루는 설정 작성 수준 0–3은 보안 강제 수준 `L0`–`L3`과 별개입니다.

```mermaid
flowchart LR
  Y["YAML 파일 (plugness.yaml, .plugness/)"] --> P["Strict 파서"]
  P --> M["팩 및 계층 병합"]
  M --> R["rules: 축약 전개"]
  R --> IR["정규 IR"]
```

프런트엔드 상세 문서는 [`plugness-iac/README.ko.md`](https://github.com/eastlighting1/Plugness-IaC/blob/main/README.ko.md)와 [팩과 프리셋](https://github.com/eastlighting1/Plugness-IaC/blob/main/docs/ko/packs-and-presets.md)을 참고하세요. *(테스트가 직접 컴파일하는 실행 가능 원문은 [`docs/user/yaml.md`](../user/yaml.md)에 있습니다.)*

## 실행 준비

`plugness` 코어, `plugness-frontend-yaml`, `plugness-frontend-onto`, 해시가 검증된 `frontends.lock`, 호스트 manifest를 모두 같은 bundle에서 준비합니다.

저장소 루트에서 개발용 bundle을 빌드하려면 다음 명령을 실행하세요.

```powershell
python assemble.py
pwsh -File tools/release/build-m3-bundle.ps1 -Online -Out dist/my-current-bundle
```

## 수준 0: 두 파일 또는 프리셋으로 시작

프로젝트 루트에 `plugness.yaml`을 만듭니다.

```yaml
apiVersion: plugness/v1alpha1
kind: Project
metadata:
  name: guide
spec:
  use: [plugness:pack/starter@1]
```

이어서 `.plugness/blueprints/worker.yaml`을 작성합니다.

```yaml
apiVersion: plugness/v1alpha1
kind: Blueprint
metadata:
  name: worker
spec:
  use: [plugness:pack/readonly@1]
  instructions: Read the project and report findings.
```

직접 파일을 만드는 대신 7개 프리셋(`starter`, `readonly`, `code-worker`, `reviewer`, `net-closed`, `shield-basic`, `multi-agent`) 중 하나로 새 디렉터리를 초기화할 수도 있습니다.

```sh
plugness init --frontend yaml --preset readonly
plugness pack lock
plugness validate
plugness fmt --check
```

`validate`는 스키마와 코어 계약을 검사합니다. 실제 호스트 설치 여부와 강제 수준은 `plan`과 `doctor --probe`로 따로 확인해야 합니다. `.plugness/packs.lock`은 코어가 관리하며 프런트엔드는 파일 계획만 반환합니다.

## 수준 1: 필요한 값만 덮어쓰기

`Blueprint.spec`에 `class: standard`, `tools: [Read]`, `fence: {fs: read_only, shell: "off"}`처럼 바꿀 값만 명시합니다. 프로젝트 설정이 팩 설정 위에 덮어씌워지며, 일반 배열은 통째로 교체됩니다. 지원하는 목록 필드에서는 `$append`와 `$prepend`로 항목을 앞뒤에 추가할 수 있습니다. Policy 규칙은 선언한 순서대로 평가되므로 앞선 `deny`를 뒤 규칙이 되돌릴 수 없습니다.

`instructions: file://instructions.md`처럼 작성하면 환경 변수 보간이나 네트워크 요청 없이 프로젝트 루트 안의 파일을 읽어 IR에 넣습니다. `file://`로 시작하는 일반 문자열이 필요하면 literal block(`|-`)을 사용하세요. 에디터 자동 완성이 필요하면 `plugness schema export`로 `.plugness/schema/`에 원격 `$ref` 없는 JSON Schema를 내보낼 수 있습니다. 알 수 없는 필드는 파일 위치, 오류 코드, 수정 힌트와 함께 거부되며 개별 오류 코드는 `plugness explain PLG-3104`처럼 조회합니다.

## 수준 2: Policy, 운영 리소스, `rules:` 축약 문법

`Policy`, `Shield`, `Check`, `Budget`, `Egress`, `Routes`, `Operations`, `Watch` 리소스는 각각 `.plugness/<kind>/` 폴더에 두고 `metadata.name`으로 참조합니다. 모든 리소스에는 `apiVersion`, `kind`, `metadata.name`, `spec`이 필요합니다.

`.plugness/policies/no-curl.yaml` 예시입니다.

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

YAML `rules:` 축약 문법은 결정론적으로 일반 IR 리소스(`Policy`, `Check`, `Brief`, `Shield`, `Watch`, Blueprint 필드)로 전개됩니다. 전개된 결과는 `plugness explain --compile`로 확인할 수 있습니다. 명시적 Policy의 `match`와 `rules:` 축약의 `when`은 서로 다른 문법이니 혼동하지 않도록 주의하세요.

## 수준 3: 포맷, 고정, 검증 및 변환

```sh
plugness fmt --check
plugness fmt --yes
plugness migrate --to plugness/v1alpha1
plugness freeze
plugness golden verify <golden-id>
plugness diff <golden-id-a> <golden-id-b>
plugness convert --to onto --out converted-onto
```

`fmt`는 주석을 유지하면서 키 순서, 인용, 들여쓰기를 정리합니다. 실제 파일 쓰기와 백업은 `fmt --yes`를 실행할 때 코어가 수행합니다.

`freeze`는 해석된 IR, 사용된 팩 내용, lock 기록, 호스트 manifest 버전을 묶어 콘텐츠 주소 기반 Golden Image를 만듭니다. `golden verify`는 일치할 때 `0`, 소스 드리프트가 있으면 `10`을 반환합니다.

`convert --to onto`는 IR을 거쳐 전개된 온톨로지 파일을 생성한 뒤 Ontology 프런트엔드로 재컴파일해 스냅샷이 일치하는지 확인하고 `roundtrip_verified`를 보고합니다. 호스트에 적용하기 전에는 `plugness plan --host codex`(또는 `claude`)와 `doctor --probe` 결과를 먼저 검토한 뒤 `apply --yes`를 실행하세요.

## Strict YAML 제약 사항

결정론적 파싱과 제한된 메모리 사용을 보장하기 위해 `plugness-iac`은 파일당 1 MiB, 프로젝트 전체 16 MiB, 최대 파일 1,024개, IR 리소스 2,048개 상한을 적용합니다. 모호하거나 동적인 YAML 구문인 anchor(`&`), alias(`*`), merge key(`<<`), 임의 tag, 중복 key는 모두 거부합니다.

또한 `Project.spec.default_domain`을 생략하면 단일 Domain이 기본값으로 자동 도출됩니다. 기본 Domain을 두지 않으려면 `default_domain: null`을 명시하세요. 이 값은 작성 전용 표식으로 IR 출력 전에 제거됩니다.
