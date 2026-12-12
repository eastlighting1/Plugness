# WBS 3.1 소스 순수성 및 MSRV 조사

조사일: 2026-11-30. 이 문서는 현재 가능한 로컬 조사 결과이며 WBS 3.1 또는 M0 완료 선언이 아니다. WBS 원문과 수용 기준을 변경하지 않는다.

## 범위와 규범

- `WBS.md:379`: pure module의 I/O 의존 금지, 양 플랫폼에서 같은 hash vector 결과. 선행 조건은 1.4와 2.2이다.
- `SRS.md:733–737`: NFR-DC-01의 crate 경계, NFR-DC-02의 canonical JSON/SHA-256/정렬/입력 clock/결정 시 정수, NFR-DC-03의 여러 소비자 공통 vector, NFR-DC-05의 오류 코드 의미 일치.
- `SRS.md:797`: Windows x64와 Linux x64 결과 동등성.
- 조사 대상은 `plugness/crates/plugness-types/src`의 Rust 파일 7개, `plugness/crates/plugness-ir/src`의 Rust 파일 91개와 두 manifest이다. 파일 수는 조사 시점 기준이다. `src` 내 단위 테스트도 검색에 포함했다. 별도 integration test, schema exporter example 및 외부 dependency 내부는 순수성 조사 범위 밖이다.
- 저장소의 `AGENTS.md` 검색 및 workspace 위 조상 경로 확인에서 적용할 파일을 발견하지 않았다.

## 실제 확인 결과

| 항목 | 관찰 | 판정 범위 |
| --- | --- | --- |
| 직접 Cargo 의존성 | types는 dependencies 없음. ir은 types, serde, serde_json, sha2, regex, regex-syntax, url만 선언 | 기존 `tools/check.mjs`의 allowlist와 일치. 외부 crate 내부까지 무부작용이라는 증명은 아님 |
| 직접 I/O/환경/시간 읽기 | 아래 검색과 grouped std import 검토에서 fs/io/process/env/thread/os 경로, SystemTime/Instant, socket 실행 타입, stdout/stderr 매크로, include/env 매크로, extern/path 우회 선언을 발견하지 않음 | 현재 로컬 소스의 정적 조사 결과 |
| 시간 입력 | `freshness.rs:36–46`은 `std::time::Duration` 값을 저장하고 `observe_at` 인자로 받음 | duration 값 연산은 clock 읽기가 아님 |
| IP 주소 | `semantic.rs:1857`, `schema/scalar.rs:235`의 `std::net::Ipv6Addr`/`IpAddr`는 문자열 파싱 | 네트워크 I/O가 아님; std::net 전체 금지는 오탐 |
| 고정 패턴 캐시 | `secret_scan.rs:4–28`의 OnceLock은 상수 regex 집합을 메모리에 초기화 | 외부 관찰값을 읽지 않음. 메모리 상태가 전혀 없다는 의미의 순수 함수 주장은 하지 않음 |
| canonical/hash | `canonical.rs:34` safe integer 검증, `:55` UTF-16 key 정렬, `:101` SHA-256 | 구현 근거가 존재; 이 조사만으로 전체 canonical 규범 수용을 인증하지 않음 |
| 부동소수점 검색 | `document.rs:354`에 `visit_f64`가 존재하며 JSON Number를 구성함 | raw JSON 파싱 단계이므로 이것만으로 결정 연산 위반이라 단정하지 않음. canonicalizer는 정수가 아닌 수를 거부함. 모든 결정 진입 경로의 정수 검증은 별도 수용 조사 대상 |

검토한 grouped std imports는 `fmt`, `str::FromStr`, `collections::BTreeSet/BTreeMap`, `sync::OnceLock`, `cmp::Ordering`이었다. `std::` 전체 검색에서 단순 값 타입·컬렉션·포맷·문자열·메모리 연산도 확인했다. `unsafe` 검색의 문자열 fixture와 `std::net` 주소 파싱을 실행 I/O로 계산하지 않았다.

## 재현한 조사 명령

workspace 루트에서 두 src 경로를 대상으로 다음 명령을 실행하고 실제 일치 위치를 읽었다. `rg`가 결과 없이 exit 1을 반환하는 것은 이 조사에서는 검색 일치 없음이다.

```powershell
rustc --version
cargo --version
rustup toolchain list
rg -n 'std::|extern\s|unsafe\b|include!|env!|option_env!|include_bytes!|include_str!|macro_rules!' Implement/plugness/crates/plugness-types/src Implement/plugness/crates/plugness-ir/src -g '*.rs'
rg -n '\b(std|alloc|core)::(fs|io|process|env|thread|os)\b|\b(SystemTime|Instant|TcpStream|TcpListener|UdpSocket|ToSocketAddrs|OpenOptions|HashMap|HashSet|RandomState|f32|f64)\b|\b(print|println|eprint|eprintln|dbg|include|include_bytes|include_str|env|option_env)!|\bextern\s+|#\[path' Implement/plugness/crates/plugness-types/src Implement/plugness/crates/plugness-ir/src -g '*.rs'
rg -n '^use std::\{' Implement/plugness/crates/plugness-types/src Implement/plugness/crates/plugness-ir/src
```

소스 검색은 Rust AST/타입 해석/매크로 확장 분석이 아니다. 문자열·주석 오탐, alias·re-export·외부 매크로·새로운 API 형태 누락 가능성이 있다. 현재 검색 결과를 수동 분류한 보고서로 남기며, 이를 자동 순수성 증명 도구로 포장하지 않는다. 기존 dependency checker는 변경하지 않았다.

## MSRV와 미완료 수용 조건

실제 설치/실행 결과:

```text
rustc 1.94.1 (e408947bf 2026-03-25)
cargo 1.94.1 (29ea6fb6a 2026-03-24)
stable-x86_64-pc-windows-msvc (active, default)
```

Workspace는 `edition = "2024"`, `rust-version = "1.85"`, resolver 3을 선언한다. Rust 1.85 toolchain은 설치되어 있지 않으므로 **MSRV 1.85 실제 빌드/테스트 미검증**이다. 설치나 네트워크 요청을 하지 않았다. 현재 stable에서 성공하는 검사 또는 manifest의 rust-version 선언만으로 MSRV 통과를 주장할 수 없다.

이 조사에서는 Rust 테스트를 재실행하지 않았다. 다른 작업의 테스트 통과 숫자를 본 조사 실행 증거로 재사용하지 않는다. Linux 실행과 Windows/Linux golden hash 비교, Rust/Node/Python/CLI/daemon 공통 vector 소비, 양 frontend 오류 의미 일치, 선행 1.4/2.2 완료 증거는 이 보고서로 충족되지 않는다. 전체 3.1 범위의 platform helper 수용도 여기서 새로 검증하지 않았다.

현재 결론은 **직접 의존성 경계와 조사한 소스에서 I/O 분리 의도에 반하는 직접 사용을 발견하지 않았음**이다. 다음 수용 증거는 설치 가능한 별도 환경의 Rust 1.85 검사 및 실제 양 OS 실행 결과로 보완해야 한다.
