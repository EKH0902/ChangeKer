# Changeker — 전체 사용 설명서

이 문서는 Changeker가 무엇인지, 지금까지 구현한 기능, 키보드 조작, 데이터 보존 범위, 안전상 주의점, 배포 및 개발 방법을 한곳에 정리합니다.

## 1. Changeker란?

Changeker는 Windows 터미널에서 키보드로 사용하는 파일 분석·기록 관리 프로그램입니다. 일반 파일 탐색기처럼 파일을 찾아 여는 것에 그치지 않고 다음 작업을 한 화면 흐름에 연결하는 것을 목표로 합니다.

- 파일의 기본 속성, 실제 형식, 해시, 압축 구조 확인
- Changeker가 파일을 관측한 시점부터 속성 및 변경 이벤트 기록
- 선택한 폴더 트리의 검색, 인덱싱 및 변경 감시
- 지원되는 파일 속성 편집 및 제한된 범위의 안전한 되돌리기
- 압축 파일 생성, 내부 항목 확인, 안전장치를 적용한 압축 해제
- SQLite 데이터베이스 백업 및 복구

인터페이스는 브라우저가 아닌 TUI(Text User Interface)입니다. 화면 아래에는 현재 화면에서 가능한 주요 키 조작이 표시되고, `?` 도움말에는 더 많은 조작법이 나옵니다. 좁은 터미널에서는 일부 단축키만 표시될 수 있으므로 `?`를 함께 참고하세요.

## 2. 지금까지 구현한 내용

Changeker는 초기 설계 단계에서 실제 실행 가능한 Windows 터미널 프로그램으로 확장되어 왔습니다.

1. Rust 기반 TUI 앱을 만들고 원클릭 실행 런처를 추가했습니다.
2. 파일 목록, 파일 정보 검사, 해시 계산, 압축 작업, 폴더 검색 및 감시 기능을 연결했습니다.
3. 파일 상태와 이벤트를 SQLite에 저장하고 백업·복구 기능을 추가했습니다.
4. `:` 명령 팔레트, 한국어/영어 전환, 도움말, 화면 하단 단축키 표시를 구현했습니다.
5. 시각 및 읽기 전용 속성 변경의 제한적 Undo, 현재 시각 입력, 시각 복사, 폴더 슬롯을 추가했습니다.
6. 한국어 UI의 일반적인 오류 표시를 한국어로 바꾸고, 상단 로고 표기를 `CHANGEKER`로 수정했습니다.
7. 여러 폴더·드라이브 동시 감시, DB 기반 해시/MIME/압축/이벤트 검색, SHA-256 변경 이벤트를 추가했습니다.
8. 스캔·검색·Inspector 분석·압축 및 압축 해제를 백그라운드에서 실행하고 하단에 흰색 진행 표시를 추가했습니다. 드라이브 선택 화면과 Windows 중요 경로 확인도 지원합니다.

현재 안내 대상 버전은 **0.0.1**입니다. 설치된 실행 파일의 버전이 다르면 일부 키나 화면 문구가 다를 수 있습니다.

## 3. 실행과 데이터 위치

### 이 컴퓨터에서 실행

- 바탕화면의 **Changeker** 바로가기를 더블클릭하거나 프로젝트 폴더에서 `Run Changeker.cmd`를 더블클릭합니다.
- 런처는 `Changeker-v*.exe` 실행 파일 중 하나를 우선 선택하고, 해당 파일이 없으면 `Changeker.exe`를 실행합니다.
- 정상 사용에 Rust, MSYS2 또는 터미널 명령 입력은 필요하지 않습니다.
- 프로그램을 종료하려면 `q` 또는 명령 팔레트의 `:exit`을 사용합니다.

### 다른 컴퓨터에 설치

배포 ZIP을 원하는 폴더에 풀고 `Run Changeker.cmd`를 실행합니다. 수신 컴퓨터에는 Rust나 MSYS2가 필요하지 않습니다. Windows x64용으로 빌드된 실행 파일이며, ZIP 안에 실행 파일·런처·사용 설명서·소스가 포함됩니다.

각 Windows 사용자 계정은 자기 로컬 데이터 폴더에 별도의 DB를 가집니다.

```text
%LOCALAPPDATA%\Changeker\changeker.sqlite3
```

폴더 슬롯, 언어 설정, 파일 이력과 해시 기록도 이 DB에 저장됩니다. 프로그램 폴더를 다른 컴퓨터로 복사해도 DB가 자동으로 함께 이동하지 않습니다. 백업을 옮겨 해당 컴퓨터에서 복구해야 데이터도 이전됩니다.

## 4. 기본 화면과 이동

| 키 | 동작 |
| --- | --- |
| `↑` / `↓`, `j` / `k` | 파일 목록에서 선택 항목 이동 |
| `Enter` | 선택 폴더 열기 또는 선택 파일 Inspector 열기 |
| `Backspace` | 탐색 화면에서 상위 폴더로 이동. 검색 결과 화면에서는 검색 결과를 닫고 원래 폴더 화면으로 돌아감 |
| 드라이브 루트에서 `Backspace` | 사용 가능한 드라이브 목록 열기 |
| 드라이브 목록에서 `Enter` | 선택한 드라이브로 이동 |
| 드라이브 목록에서 `Backspace` 또는 `Esc` | 이전 드라이브 폴더로 돌아가기 |
| `Esc` | 팝업을 취소하거나 이전 화면으로 돌아가기 |
| `Tab` / `Shift+Tab` | 목록 화면의 선택 항목 세부 정보 스크롤 |
| `PageUp` / `PageDown` | Inspector와 History 내용 스크롤 |
| `?` | 전체 키보드 도움말 열기 |
| 목록 화면에서 `q` 또는 `Ctrl+C` | 프로그램 종료 |
| 다른 화면에서 `:exit` | 프로그램 종료 |
| `:` | 명령 팔레트 열기 |

화면 아래 단축키 표시줄은 사용 가능한 기능을 키 캡슐 형태로 보여줍니다. 터미널 너비가 부족하면 앞쪽의 주요 키만 보일 수 있습니다. 키 이름을 줄임말로 오해하지 않도록 `BS` 대신 `Backspace`처럼 키 자체의 이름을 표시합니다.

상단에는 현재 화면과 폴더 경로가 보입니다. 상태 줄에는 작업 결과, 감시 상태 또는 오류가 표시됩니다. 한국어 모드에서는 일반 오류를 한국어로 안내하며, 가능한 경우 파일 경로와 Windows 오류 코드를 함께 보존합니다. 번역할 수 없는 내부 오류는 구체적인 영어 원문 대신 한국어 일반 오류 안내가 나올 수 있습니다.

인덱싱, 검색, Inspector 분석, 감시 루트 기준 스캔, 압축 생성 및 압축 해제처럼 시간이 걸리는 작업은 백그라운드로 실행합니다. 작업 중 하단에 흰색 애니메이션 막대가 표시되고, 스캔·검색은 처리한 항목 수도 보여줍니다. 작업이 끝나면 결과나 오류가 상태 줄에 나타납니다.

### 화면 간 이동 예

1. 목록에서 파일을 선택하고 `Enter` 또는 `i`를 눌러 Inspector를 엽니다.
2. Inspector에서 `h`로 변경 이력을 보거나 `e`로 속성 편집 메뉴를 엽니다.
3. 이력이나 편집 화면에서 `u`를 눌러 지원되는 최근 속성 변경을 되돌립니다.
4. `Esc`로 이전 화면으로 돌아갑니다.

## 5. 드라이브와 폴더 이동

`g`를 누른 뒤 폴더 경로를 입력하면 해당 위치로 이동합니다. 예:

```text
C:\
D:\
D:\Photos
C:\Users\사용자이름\Documents
```

공백이 들어간 경로는 입력창에 그대로 입력할 수 있습니다. 경로가 존재하지 않거나 접근 권한이 없으면 오류가 표시됩니다.

`C:\`, `D:\`처럼 드라이브의 최상위 폴더에서 `Backspace`를 한 번 더 누르면 Windows에서 사용할 수 있는 드라이브 목록을 엽니다. 목록에서 드라이브를 선택하고 `Enter`를 누르세요. 드라이브가 여러 개인 컴퓨터에서도 경로를 직접 입력하지 않고 이동할 수 있습니다.

Windows 폴더, Program Files, ProgramData 및 일부 부팅·시스템 파일을 열거나 탐색하려 할 때는 경고가 표시됩니다. 계속하려면 확인창에 `YES`를 입력하고, 취소하려면 `Esc`를 누르세요. 이 감지는 알려진 시스템 경로를 기준으로 하므로 모든 중요 파일을 완벽히 판별하는 보안 경계는 아닙니다. 관리자 권한을 자동으로 요청하거나 보호 기능을 우회하지 않습니다.

현재 폴더의 감시를 `w` 또는 `:watch`로 등록하면 해당 루트와 하위 폴더를 감시합니다. 다른 드라이브나 폴더로 이동해 다시 감시를 시작하면 기존 루트를 유지한 채 동시에 추가 감시합니다. 등록 루트는 DB에 저장되며 다음 실행 때 자동으로 다시 감시를 시작합니다. 감시 목록에서 감시를 관리하고 루트를 전환할 수 있습니다.

| 동작 | 키 / 명령 |
| --- | --- |
| 현재 폴더를 감시 루트로 추가 | `w`, `:watch`, `:watch-add` |
| 활성 루트 감시 중지 및 등록 제거 | `W`, `:unwatch`, `:watch-remove` |
| 감시 루트 목록 열기 | `:watch-list` |
| 목록에서 폴더로 이동 | `↑` / `↓`, `Enter` |
| 선택한 루트 등록 해제 | `d` |
| 감시 중인 루트 간 전환 및 해당 폴더로 이동 | `]` / `[` 또는 `:watch-next` |

감시 기준 스캔은 파일 속성과 이미 저장된 SHA-256이 있는 파일의 변경 여부를 확인합니다. 파일 목록을 DB에 인덱싱할 뿐 파일 내용을 DB에 복사하지 않습니다. 드라이브 루트 전체 감시는 많은 파일을 훑고 OS 자원을 사용할 수 있으므로 필요한 범위만 등록하세요.

### 폴더 슬롯(북마크)

자주 사용하는 폴더를 최대 5개 슬롯에 저장할 수 있습니다.

- 현재 폴더를 저장: `Ctrl+1`부터 `Ctrl+5`
- 저장된 폴더로 이동: `Alt+1`부터 `Alt+5`
- 명령으로 저장: `:mark 1`
- 명령으로 이동: `:slot 1`

명령의 슬롯 번호는 1~5입니다. 저장한 경로를 삭제·이동했거나 드라이브를 사용할 수 없으면 슬롯 이동에 실패하며, 원래 폴더를 임의로 대체하지 않습니다.

## 6. 검색

현재 폴더와 그 하위 폴더를 검색하려면 `/`를 누릅니다. `:search` 명령도 같은 검색 입력을 엽니다. 조건은 파일명, 확장자, 형식, 크기, 수정 날짜입니다.

| 입력 예 | 의미 |
| --- | --- |
| `report` 또는 `name:report` | 이름에 `report`가 포함된 파일 |
| `ext:png`, `ext:.jpg` | 확장자가 PNG 또는 JPG인 파일 |
| `type:image`, `type:pdf` | 판별된 형식 또는 MIME에 해당 문자열이 포함된 파일 |
| `size>10mb` | 10 MiB보다 큰 파일 |
| `size<2gb` | 2 GiB보다 작은 파일 |
| `modified>2026-01-01` | 해당 날짜 이후 수정된 파일 |
| `hash:a1b2` | DB에 기록된 SHA-256 값에 `a1b2`가 포함된 파일 |
| `mime:image/` | 판별된 MIME 유형에 `image/`가 포함된 파일 |
| `archive:true` / `archive:false` | 압축 파일만 / 압축 파일이 아닌 항목 |
| `event:renamed` | DB 이력에 이벤트 종류 `renamed`가 기록된 파일 |

크기 단위는 B, KB/KiB, MB/MiB, GB/GiB, TB/TiB이며, 현재 크기 비교는 1024 단위로 계산합니다. 검색 결과에서 파일을 선택해 Inspector를 열거나 `h`로 이력을 볼 수 있습니다.

검색은 현재 폴더 아래의 파일을 대상으로 합니다. `hash:`와 `event:`는 Changeker DB의 기록을 이용하므로 이전에 검사·관측되어 관련 정보가 저장된 파일만 찾습니다. `mime:`와 `archive:`는 파일 내용을 읽어 형식을 판별하므로 파일 수가 많거나 접근 권한이 제한된 경우 시간이 걸릴 수 있습니다. 권한이 없거나 사라진 경로는 건너뛸 수 있고, 검색 결과 수와 오류 경로 수가 상태 줄에 나옵니다.

## 7. File Inspector

파일을 선택한 상태에서 `Enter` 또는 `i`를 누르면 파일을 검사합니다. 검사 항목은 다음과 같습니다.

- 파일 경로, 크기, 생성·수정·접근 시각
- 파일시스템 속성 요약
- 내용 시그니처를 바탕으로 판별한 파일 형식과 MIME 유형
- 확장자와 판별 형식의 일치 여부(지원되는 형식만 판정)
- MD5, SHA-1, SHA-256, SHA-512 해시
- 지원되는 ZIP, TAR, GZIP 압축 파일의 내부 항목 및 크기

해시는 파일을 스트리밍 방식으로 읽습니다. 이전 해시가 있으면 비교하고, 현재 해시를 DB에 저장합니다. 해시는 내용을 비교하는 값일 뿐 과거 파일 내용 자체를 저장하거나 복구하지 않습니다. 보안 목적의 무결성 비교에는 SHA-256을 사용하세요. MD5와 SHA-1은 기존 기록 호환 등 제한적 용도로만 사용하세요.

형식을 판별하지 못하면 `Unknown`으로 표시됩니다. 이는 확장자가 맞다는 의미가 아닙니다. 검사 도중 파일이 바뀌면 일관된 결과를 보장할 수 없어 다시 검사하라는 오류가 표시될 수 있습니다.

## 8. 변경 이력과 감시

### 기록이 시작되는 시점

Changeker는 실행 전 과거 기록을 자동으로 복구하지 않습니다. 파일을 처음 스캔하거나 관측한 시점부터 상태와 이벤트를 축적합니다. DB에는 파일 식별 정보, 경로, 스냅샷, 이벤트, 해시, 사용자 작업 기록 등이 저장됩니다.

### 수동 인덱싱

1. `g`를 눌러 인덱싱할 폴더나 드라이브 루트로 이동합니다.
2. `s`를 눌러 하위 폴더를 재귀적으로 스캔합니다.
3. 끝나면 파일 수와 오류 수가 상태 줄에 표시됩니다.

인덱싱은 그 시점의 기본 파일 상태를 DB에 관측·기록합니다. 파일 원본을 DB에 복사하지 않습니다.

### 폴더 감시

1. 감시할 루트로 이동합니다.
2. `w`를 눌러 감시를 시작합니다. 시작할 때 기존 파일 상태를 기준선으로 스캔한 뒤 파일시스템 알림을 받습니다.
3. `W` 또는 `:unwatch`를 눌러 감시를 중지합니다.

`:watch`는 감시를 시작하고, 감시 상태와 루트 경로는 화면에 표시됩니다. 이미 감시 중일 때 다시 시작하면 오류 안내가 나옵니다. 파일 생성·삭제·이름 변경·수정 알림과 관측된 메타데이터 차이를 DB에 기록하려고 시도합니다.

Windows 파일시스템 알림은 권한, 파일시스템 종류, 대량 변경, OS 이벤트 버퍼 등의 영향을 받습니다. 모든 변경을 빠짐없이 또는 실시간으로 기록한다고 보장하지 않습니다. 감시 중 파일 생성 시 SHA-256 기준값을 저장하고, 수정 알림을 받으면 현재 해시와 이전 기록을 비교합니다. 해시가 달라진 경우 `hash_changed` 이력을 남깁니다. 이미 SHA-256이 기록된 파일은 수동 재스캔 때 크기나 수정 시각이 바뀐 경우 다시 해시를 비교합니다.

Changeker가 이전에 해시를 저장하지 않은 파일은 최초 변경 알림이 새 기준값이 될 수 있어 그 변경 자체를 과거 값과 비교할 수 없습니다. 감시 전 기준 해시가 꼭 필요한 파일은 Inspector에서 SHA-256을 먼저 계산하세요. 파일시스템 알림 누락이나 같은 크기·같은 수정 시각으로 내용을 바꾸는 경우를 완전히 막을 수는 없습니다. 내용 동일성은 Inspector에서 다시 해시를 계산해 확인하세요.

### 이력 보기

- 목록에서 파일을 선택하고 `h`를 누르거나 `:history`를 입력합니다.
- Inspector에서도 `h`를 누를 수 있습니다.
- 기록은 시간 역순으로 나타나며 저장된 이벤트는 변경 전·후 정보를 표시합니다.
- DB가 없거나 파일을 아직 관측하지 않았다면 기존의 과거 이력은 표시되지 않습니다.

### Undo

파일을 선택한 상태에서 `u`를 누르거나 `:undo`를 실행하면 Changeker가 기록한 되돌릴 수 있는 가장 최근 시각 또는 읽기 전용 속성 변경을 복원합니다. Inspector, History, Metadata Editor 화면에서도 `u`를 사용할 수 있습니다.

- 현재 값이 변경 이벤트의 기록된 “변경 후” 값과 같을 때만 복원합니다.
- 이후 외부 변경 등으로 현재 값이 달라졌다면 덮어쓰지 않고 되돌리기를 거부합니다.
- 되돌림 또한 별도의 이벤트와 작업으로 DB에 기록되고 History에서 원 이벤트에 되돌림 표시가 붙습니다.
- 파일 이름, 파일 내용, 삭제된 파일, 압축 작업, 일반 ACL 권한 변경은 이 Undo에서 복구하지 않습니다.
- Changeker는 파일 내용을 백업하지 않으므로 삭제 파일이나 과거 내용은 복원할 수 없습니다.

## 9. Metadata Editor와 시각 단축 입력

파일을 선택하고 `e`를 누른 다음 화살표 키로 항목을 선택하고 `Enter`를 누릅니다. 항목은 생성 시각, 마지막 수정 시각, 마지막 접근 시각, 파일명, 읽기 전용 속성입니다.

### 시각 입력

편집 입력창에서는 입력란 바로 아래에 현재 항목의 입력 형식과 사용 가능한 단축키가 표시됩니다. 날짜를 입력할 때는 `YYYY-MM-DD HH:MM:SS` 형식을 안내하고, 생성·수정 시각에서 쓸 수 있는 현재 시각 및 다른 시각 복사 키도 함께 보여줍니다. 파일명·읽기 전용·경로 입력창도 각각 허용되는 입력 형식을 안내합니다.

직접 입력할 때는 다음 로컬 시간 형식을 사용합니다.

```text
YYYY-MM-DD HH:MM:SS
예: 2026-12-05 15:30:00
```

입력 프롬프트가 비어 있을 때 아래 단축키를 누르면 값이 입력됩니다. 해당 값을 확인한 후 `Enter`를 눌러 적용합니다.

| 대상 항목 | 입력 | 결과 |
| --- | --- | --- |
| 생성 시각 | `N` | 현재 시각 |
| 수정 시각 | `N` | 현재 시각 |
| 접근 시각 | `N` | 현재 시각 |
| 생성 시각 | `M` | 현재 수정 시각 복사 |
| 수정 시각 | `C` | 현재 생성 시각 복사 |

단축키는 각 항목에서 의미가 명확할 때만 적용됩니다. 화면 아래에는 그 입력에서 지원되는 복사 키가 표시됩니다. `M`/`C`는 메타데이터 항목 사이의 복사 기능이며 파일 이름을 뜻하지 않습니다.

### 다른 항목 편집

- **파일명**: 새 파일 이름만 입력합니다. 경로 이동은 허용하지 않으며, Windows에서 사용할 수 없는 문자와 이미 존재하는 이름은 거부합니다.
- **읽기 전용**: `y`로 켜고 `n`으로 끕니다. 입력창에는 현재 값의 반대 상태가 기본 입력으로 제시됩니다.

변경 전 값을 기록하고 적용 후 운영체제에서 확인한 값을 기록합니다. 권한·파일시스템·Windows API 제한으로 실패하면 오류를 안내합니다. 사진 EXIF, 문서 작성자 정보 등 파일 내부 메타데이터 편집은 아직 구현되지 않았습니다.

## 10. 압축 검사, 생성 및 해제

### 압축 생성 단축키

압축할 파일 또는 폴더를 선택한 상태에서 키를 누릅니다. 제안된 출력 경로를 확인하고 `Enter`로 실행합니다.

| 키 | 작업 |
| --- | --- |
| `c` | ZIP 생성 |
| `z` | 선택한 단일 파일을 GZIP으로 압축 |
| `t` | TAR 생성 |
| `T` | TAR.GZ 생성 |

GZIP은 단일 파일용입니다. 폴더를 압축하려면 ZIP, TAR 또는 TAR.GZ를 사용하세요. 같은 이름의 출력 파일이 있으면 덮어쓰지 않습니다.

### 압축 내부 확인과 해제

지원되는 ZIP/TAR/GZIP 파일은 Inspector에서 내부 구조를 볼 수 있습니다. 압축 해제는 파일을 선택하고 `x`를 누른 뒤 출력 경로를 확인해 `Enter`를 누릅니다.

안전 제한:

- 출력 위치는 새 폴더 또는 비어 있는 폴더여야 합니다.
- 기존 파일을 덮어쓰지 않습니다.
- ZIP/TAR 경로 탈출과 심볼릭 링크를 차단합니다. TAR에서 일반 파일·폴더가 아닌 링크 항목은 해제하지 않습니다.
- 최대 10,000개 항목, 최대 2 GiB의 압축 해제 크기를 허용합니다.
- 우선 임시 폴더에 해제한 뒤 성공한 경우에만 출력 위치로 옮깁니다.
- 손상된 압축 파일이나 안전 한도 초과 시 작업을 중지하고 임시 결과를 정리합니다.

압축 생성 기능은 현재 ZIP, GZIP, TAR, TAR.GZ를 제공합니다. RAR, 7z 등 다른 형식의 생성은 지원하지 않으며 내부 검사·해제 지원도 형식별로 제한됩니다.

## 11. 명령 팔레트와 언어

`:`를 누르고 명령을 입력한 뒤 `Enter`를 누릅니다. 앞의 콜론은 생략해도 됩니다. 예를 들어 `lang ko`와 `:lang ko`는 같습니다.

| 명령 | 기능 |
| --- | --- |
| `:lang ko` | 한국어로 전환하고 DB에 저장 |
| `:lang en` | 영어로 전환하고 DB에 저장 |
| `:exit`, `:quit`, `:q` | Changeker 종료 |
| `:help` | 키 도움말 |
| `:status` | 언어, 현재 폴더, 항목 수, 감시 상태, DB 위치 확인 |
| `:refresh` | 현재 폴더 목록 새로 고침 |
| `:version` | 앱 버전 표시 |
| `:search` | 검색 입력 열기 |
| `:inspect` | 선택 파일 검사 |
| `:history` | 선택 파일 이력 보기 |
| `:undo` | 최근 지원 속성 변경 되돌리기 |
| `:mark 1` | 현재 폴더를 1번 슬롯에 저장(1~5) |
| `:slot 1` | 1번 슬롯 폴더로 이동 |
| `:scan` | 현재 루트 인덱싱 |
| `:watch`, `:unwatch` | 감시 시작·중지 |
| `:watch-add` | 현재 폴더를 추가 감시 루트로 등록 |
| `:watch-remove` | 활성 감시 루트를 제거 |
| `:watch-list` | 등록된 감시 루트 목록 열기 |
| `:watch-next` | 다음 활성 감시 루트로 이동 |
| `:backup` | DB 백업 |
| `:restore` | DB 복구 절차 시작 |
| `:integrity` | DB 무결성 검사 |

새 설치의 기본 언어는 한국어입니다. `:lang` 설정은 DB에 저장되어 다음 실행에도 유지됩니다. 한국어 모드의 오류 메시지는 일반적인 입력 오류, OS 파일 오류, DB/압축 관련 오류를 한국어로 안내합니다. 파일 경로, 파일 형식명 같은 고유 값은 원문으로 유지될 수 있습니다.

## 12. 데이터베이스, 백업 및 복구

데이터베이스 기본 위치:

```text
%LOCALAPPDATA%\Changeker\changeker.sqlite3
```

DB에는 대략 다음 종류의 데이터가 들어갑니다.

- 파일 식별자, 현재 경로, 관측한 파일 속성
- 파일이 관측된 경로와 시간별 스냅샷
- 생성·삭제·이름 변경·속성 변경 등 이벤트
- 알고리즘별 해시 기록
- 수행한 작업과 결과
- 스캔 실행 정보, 언어 설정, 폴더 슬롯
- 지원되는 되돌리기와 되돌림 연결 기록

### 백업과 복구

- `b` 또는 `:backup`: `%LOCALAPPDATA%\Changeker\backups`에 SQLite 백업을 생성합니다.
- `r` 또는 `:restore`: 백업 파일 경로를 입력한 다음 `RESTORE`를 정확하게 입력해 최종 확인합니다.
- `:integrity`: 현재 DB의 SQLite 무결성 상태를 검사합니다.

복구는 현재 DB를 백업 시점의 데이터로 교체합니다. 복구 전에 최신 백업을 따로 보관하세요. Changeker는 복구 전 백업 파일의 무결성을 확인하고, 복구 후에도 DB 검사를 수행합니다. 복구 시점 이후 DB에 쌓인 이력은 복구된 백업에 들어 있지 않으면 사라집니다.

## 13. 구현 구조와 기술

Changeker는 Rust 2021 기반 단일 Windows TUI 실행 파일입니다. 웹 브라우저 UI를 사용하지 않습니다. 주요 모듈은 다음과 같습니다.

| 파일 | 역할 |
| --- | --- |
| `src/main.rs` | 시작·종료, 터미널 모드 전환, 실행 오류 출력 |
| `src/app.rs` | 앱 상태, 키보드 처리, 화면 간 이동, 명령, 파일 작업 흐름 |
| `src/tui.rs` | Ratatui 기반 터미널 화면, 도움말, 상태 줄, 키 표시 |
| `src/database.rs` | SQLite 스키마, 파일 상태·이력·설정·백업 관리 |
| `src/model.rs` | 파일 목록 항목과 파일시스템 스냅샷 모델 |
| `src/analysis.rs` | 형식 판별, 해시 계산, 검사 결과 구성 |
| `src/operations.rs` | 시각·읽기 전용 편집, 이름 변경, 압축·압축 해제 |
| `src/watcher.rs` | Windows 폴더 변경 알림 감시 |

주요 라이브러리는 Ratatui/Crossterm(TUI와 키보드), rusqlite(SQLite), notify(파일 감시), infer(파일 형식 시그니처), SHA/MD5 라이브러리(해시), zip/tar/flate2(압축)입니다. Windows 파일 시각 수정은 Windows 파일 API를 사용합니다.

## 14. 현재 범위와 제한 — 꼭 읽어주세요

Changeker는 지속적으로 확장 중인 도구이며, 다음 기능을 보장하지 않습니다.

- 최초 관측 이전에 발생한 과거 이력을 복원하지 않습니다.
- 파일 내용을 백업하지 않으므로 삭제 파일이나 이전 파일 내용을 복구하지 않습니다.
- 감시 알림이 모든 변경을 놓치지 않는다고 보장하지 않습니다. 파일 내용 변경 판단에는 해시가 필요합니다.
- 검색은 현재 폴더 트리 내에서 수행됩니다. 여러 감시 루트는 동시에 알림을 받지만, 감시되지 않는 루트의 파일까지 한 번에 전역 검색하지는 않습니다.
- 모든 파일 형식의 내부 구조와 메타데이터를 읽거나 편집하지 않습니다. 현재 형식 탐지·압축 지원은 라이브러리와 형식에 한정됩니다.
- 사진 EXIF, 문서 내부 작성자 등 형식별 메타데이터 편집은 지원하지 않습니다.
- ACL 전체 권한 편집, 소유권 변경, 관리자 권한 상승, Windows USN Journal 기반 과거 이벤트 재생은 구현되어 있지 않습니다.
- Undo는 특정 메타데이터 변경에 한정되며 이름·내용·삭제·압축 작업은 되돌리지 않습니다.
- 파일 접근 권한, 파일시스템 특성, OS 제한에 따라 읽기·쓰기·감시가 실패할 수 있습니다. 권한 우회나 관리자 권한 자동 요청은 하지 않습니다.
- 일반 파일시스템 시각 정확도와 표시 해상도는 파일시스템에 따라 다를 수 있습니다.
- TUI 화면은 작은 터미널에서도 작동하도록 조정하지만, 매우 좁으면 단축키 표시와 상세 정보가 일부 생략되거나 스크롤이 필요합니다.
- 시스템 경로 경고는 알려진 Windows 시스템 및 프로그램 폴더를 기준으로 한 실수 방지 장치이며, 파일 접근 권한이나 시스템 보호 기능을 대체하지 않습니다.

시스템 파일을 직접 수정하거나 대량 편집하기 전에 백업을 만들고, 먼저 중요하지 않은 테스트 파일로 작업해 보세요.

## 15. 개발·테스트·배포

### 개발 환경

실행 파일을 사용하는 일반 사용자는 이 도구가 필요하지 않습니다. 소스를 직접 빌드하는 개발 환경에는 Rust stable과 Windows GNU 링커가 필요합니다. 이 프로젝트의 개발 환경은 MSYS2 MINGW64 GCC를 사용했습니다.

```powershell
cargo test --locked
cargo clippy --all-targets --locked -- -D warnings
cargo build --release --locked
```

### 배포 패키지 생성

프로젝트 폴더에서 다음을 실행하면 스크립트가 테스트, Release 빌드, ZIP 생성, SHA-256 체크섬 생성을 수행합니다.

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File .\package-release.ps1
```

`ExecutionPolicy Bypass`는 해당 PowerShell 프로세스에만 적용됩니다. 생성 위치는 기본적으로 `dist`이며, 같은 버전의 ZIP이 이미 있으면 덮어쓰지 않도록 중단합니다. 패키지에는 Windows 실행 파일, 런처, 문서, Cargo 파일과 Rust 소스가 들어갑니다.

외부에 배포할 때는 ZIP과 `.sha256` 체크섬을 함께 제공하고, 체크섬을 확인하세요. 현재 소스 라이선스가 지정되지 않았으므로 공개 재사용·수정·재배포를 허용하려면 먼저 라이선스를 정해야 합니다. 공개 배포 전에는 의존성 라이선스와 Windows 코드 서명도 검토하세요.

## 16. 빠른 시작 예시

```text
1. Changeker를 실행한다.
2. g를 누르고 D:\Work 를 입력한 뒤 Enter를 누른다.
3. s를 눌러 해당 폴더 트리를 DB에 인덱싱한다.
4. / 를 눌러 ext:png 또는 name:report 를 검색한다.
5. 파일을 선택하고 Enter 또는 i로 검사한다.
6. h로 이력, e로 속성을 편집한다.
7. 지원되는 편집을 잘못했다면 u로 안전하게 되돌린다.
8. 자주 쓰는 폴더에서 Ctrl+1로 슬롯을 저장하고 Alt+1로 다시 연다.
9. b로 Changeker DB 백업을 만든다.
```

파일 내용의 과거 상태가 필요하다면 Changeker 이력만으로는 충분하지 않습니다. 별도의 백업 프로그램이나 버전 관리·백업 정책을 함께 사용하세요.

### 안내 : 해당 안내문은 AI를 사용하여 자동 생성되었습니다.

-------------------------------------------------------------------------------------------------------------------------

# Changeker — Complete User Guide

This document provides a comprehensive overview of Changeker, including its implemented features, keyboard controls, data retention scope, safety considerations, distribution, and development procedures.

## 1. What Is Changeker?

Changeker is a keyboard-driven file analysis and history management application that runs in the Windows terminal. Rather than simply browsing and opening files like a conventional file explorer, Changeker aims to bring the following tasks together into a single workflow:

- Inspect basic file properties, actual file formats, hashes, and archive structures
- Record file properties and change events from the time Changeker first observes a file
- Search, index, and monitor selected directory trees
- Edit supported file properties and safely undo changes within a limited scope
- Create archives, inspect their contents, and extract them with safety restrictions
- Back up and restore the SQLite database

Changeker uses a TUI (Text User Interface), not a web browser interface. The bottom of the screen displays the main keyboard shortcuts available in the current view, while the `?` help screen provides additional controls. Some shortcuts may be hidden when the terminal window is too narrow, so refer to the `?` help screen as well.

## 2. Implemented Features

Changeker has evolved from an initial design into a functional Windows terminal application.

1. Built a Rust-based TUI application and added a one-click launcher.
2. Integrated file listing, file inspection, hash calculation, archive operations, directory search, and file monitoring.
3. Added SQLite storage for file states and events, along with database backup and restoration.
4. Implemented the `:` command palette, Korean/English language switching, help screen, and bottom shortcut bar.
5. Added limited Undo support for timestamp and read-only attribute changes, current-time input shortcuts, timestamp copying, and folder slots.
6. Localized common error messages in the Korean UI and changed the top logo text to `CHANGEKER`.
7. Added simultaneous monitoring of multiple folders and drives, database-backed hash/MIME/archive/event searches, and SHA-256 change events.
8. Moved scanning, searching, Inspector analysis, archive creation, and extraction to background tasks. Added a white progress indicator at the bottom of the screen, drive selection, and confirmation prompts for important Windows paths.

The version covered by this guide is **0.2.8**. If your installed executable uses a different version, some keyboard shortcuts or screen labels may differ.

## 3. Running Changeker and Data Locations

### Running on This Computer

- Double-click the **Changeker** shortcut on your desktop, or double-click `Run Changeker.cmd` in the project folder.
- The launcher prioritizes one of the `Changeker-v*.exe` executables. If none is available, it runs `Changeker.exe`.
- You do not need Rust, MSYS2, or terminal commands for normal use.
- To exit the application, press `q` or enter `:exit` in the command palette.

### Installing on Another Computer

Extract the distribution ZIP file into a folder of your choice and run `Run Changeker.cmd`. The receiving computer does not need Rust or MSYS2.

The executable is built for Windows x64. The ZIP package includes the executable, launcher, user guide, and source code.

Each Windows user account maintains its own database in its local application data directory:

```text
%LOCALAPPDATA%\Changeker\changeker.sqlite3
```

Folder slots, language settings, file history, and hash records are also stored in this database.

Copying the program folder to another computer does not automatically transfer the database. To migrate your data, move a database backup and restore it on the destination computer.

## 4. Main Screen and Navigation

| Key | Action |
| --- | --- |
| `↑` / `↓`, `j` / `k` | Move the selection in the file list |
| `Enter` | Open the selected folder or open the selected file in Inspector |
| `Backspace` | Navigate to the parent folder. In search results, close the results and return to the original folder view |
| `Backspace` at a drive root | Open the list of available drives |
| `Enter` in the drive list | Navigate to the selected drive |
| `Backspace` or `Esc` in the drive list | Return to the previous drive folder |
| `Esc` | Cancel a popup or return to the previous screen |
| `Tab` / `Shift+Tab` | Scroll through the selected item's details in the list view |
| `PageUp` / `PageDown` | Scroll through Inspector and History content |
| `?` | Open the complete keyboard help screen |
| `q` or `Ctrl+C` in the list view | Exit the application |
| `:exit` on other screens | Exit the application |
| `:` | Open the command palette |

The shortcut bar at the bottom displays available actions as key indicators. If the terminal is too narrow, only the most important shortcuts may be visible. Key names are displayed using their full names, such as `Backspace`, rather than abbreviations like `BS`, to avoid confusion.

The top of the screen displays the current view and folder path. The status line displays operation results, monitoring status, or errors.

In Korean mode, common errors are displayed in Korean. File paths and Windows error codes are preserved whenever possible. Some internal errors that cannot be translated may be presented as general Korean error messages rather than their specific English originals.

Operations that may take time are executed in the background. These include indexing, searching, Inspector analysis, scans of monitored roots, archive creation, and extraction.

A white animated progress bar appears at the bottom of the screen while a task is running. Scanning and searching tasks also display the number of items processed. When a task finishes, its result or error is displayed in the status line.

### Example of Navigating Between Screens

1. Select a file in the list and press `Enter` or `i` to open Inspector.
2. In Inspector, press `h` to view its history or `e` to open the metadata editing menu.
3. In the history or editing screen, press `u` to undo a supported recent property change.
4. Press `Esc` to return to the previous screen.

## 5. Navigating Drives and Folders

Press `g` and enter a folder path to navigate to that location.

Examples:

```text
C:\
D:\
D:\Photos
C:\Users\YourUsername\Documents
```

Paths containing spaces can be entered directly in the input field. An error is displayed if the path does not exist or you do not have permission to access it.

When you are at a drive's root directory, such as `C:\` or `D:\`, press `Backspace` once more to open the list of available Windows drives.

Select a drive from the list and press `Enter` to navigate to it. This allows you to switch between drives without manually entering their paths, even on computers with multiple drives.

Warnings are displayed when you attempt to open or browse Windows folders, Program Files, ProgramData, and certain boot or system files.

To continue, enter `YES` in the confirmation prompt. Press `Esc` to cancel.

This detection is based on known system paths and is not a security boundary capable of identifying every important file. Changeker does not automatically request administrator privileges or bypass system protections.

### Monitoring Multiple Folders

Press `w` or use `:watch` to register the current folder as a monitoring root. Changeker monitors that root and its subdirectories.

If you move to another drive or folder and start monitoring again, the new root is added while the existing monitoring roots remain active. Multiple roots can therefore be monitored simultaneously.

Registered roots are saved in the database and monitoring automatically resumes when Changeker is launched again.

You can manage registered roots and switch between them from the monitoring list.

| Action | Key / Command |
| --- | --- |
| Add the current folder as a monitoring root | `w`, `:watch`, `:watch-add` |
| Stop monitoring and remove the active root | `W`, `:unwatch`, `:watch-remove` |
| Open the monitoring root list | `:watch-list` |
| Move through the list and navigate to a folder | `↑` / `↓`, `Enter` |
| Unregister the selected root | `d` |
| Switch between monitored roots and navigate to the selected folder | `]` / `[` or `:watch-next` |

A scan of a monitored root checks file properties and detects changes in files that already have a stored SHA-256 hash.

Indexing a directory stores file information in the database; it does not copy file contents into the database.

Monitoring an entire drive may involve scanning a large number of files and consuming significant system resources. Register only the folders you actually need.

### Folder Slots (Bookmarks)

You can save frequently used folders in up to five slots.

- Save the current folder: `Ctrl+1` through `Ctrl+5`
- Navigate to a saved folder: `Alt+1` through `Alt+5`
- Save using a command: `:mark 1`
- Navigate using a command: `:slot 1`

Command slot numbers range from 1 to 5.

If a saved path has been deleted, moved, or its drive is unavailable, navigation to that slot will fail. Changeker will not automatically replace the saved location with another folder.

## 6. Search

Press `/` to search the current folder and its subdirectories. The `:search` command opens the same search input.

Search conditions include file names, extensions, file formats, sizes, and modification dates.

| Example | Meaning |
| --- | --- |
| `report` or `name:report` | Files whose names contain `report` |
| `ext:png`, `ext:.jpg` | Files with the PNG or JPG extension |
| `type:image`, `type:pdf` | Files whose detected format or MIME type contains the specified string |
| `size>10mb` | Files larger than 10 MiB |
| `size<2gb` | Files smaller than 2 GiB |
| `modified>2026-01-01` | Files modified after the specified date |
| `hash:a1b2` | Files whose SHA-256 value stored in the database contains `a1b2` |
| `mime:image/` | Files whose detected MIME type contains `image/` |
| `archive:true` / `archive:false` | Archive files only / non-archive items only |
| `event:renamed` | Files with a `renamed` event recorded in their database history |

Supported size units are B, KB/KiB, MB/MiB, GB/GiB, and TB/TiB. Current size comparisons use a base of 1024.

From the search results, you can select a file and open Inspector or press `h` to view its history.

Search operates on files under the current folder.

The `hash:` and `event:` filters use records stored in the Changeker database. Therefore, they can only find files that have previously been inspected or observed and have relevant information saved.

The `mime:` and `archive:` filters determine file formats by reading file contents. These searches may take time when many files are present or access permissions are restricted.

Paths that cannot be accessed or no longer exist may be skipped. The status line displays the number of search results and the number of paths that produced errors.

## 7. File Inspector

Select a file and press `Enter` or `i` to inspect it.

The inspection includes:

- File path, size, creation time, modification time, and access time
- A summary of filesystem attributes
- Detected file format and MIME type based on content signatures
- Whether the file extension matches the detected format, for supported formats
- MD5, SHA-1, SHA-256, and SHA-512 hashes
- Internal entries and sizes of supported ZIP, TAR, and GZIP archives

Hash calculations read files using a streaming approach.

If a previous hash exists, Changeker compares it with the newly calculated value and stores the current hash in the database.

A hash is a value used to compare file contents. It does not store the previous file contents or allow them to be restored.

Use SHA-256 for integrity comparisons where security matters. MD5 and SHA-1 should be used only for limited purposes, such as compatibility with existing records.

If Changeker cannot identify a file format, it displays `Unknown`. This does not mean that the file's extension is correct.

If a file changes during inspection, Changeker may be unable to guarantee a consistent result and may ask you to inspect it again.

## 8. File History and Monitoring

### When Does Recording Begin?

Changeker does not automatically recover events that occurred before it was first used.

It begins collecting file states and events from the time a file is first scanned or observed.

The database stores information such as file identifiers, paths, snapshots, events, hashes, and user operation records.

### Manual Indexing

1. Press `g` to navigate to the folder or drive root you want to index.
2. Press `s` to recursively scan its subdirectories.
3. When the scan finishes, the number of files and errors is displayed in the status line.

Indexing records the basic file states observed at that point in time. It does not copy the original files into the database.

### Folder Monitoring

1. Navigate to the folder you want to monitor.
2. Press `w` to start monitoring. Changeker first scans the existing files to establish a baseline, then begins receiving filesystem notifications.
3. Press `W` or use `:unwatch` to stop monitoring.

The `:watch` command starts monitoring. The monitoring status and root path are displayed on the screen.

If you attempt to start monitoring again while it is already active, an error message is displayed.

Changeker attempts to record file creation, deletion, renaming, and modification notifications, along with observed metadata differences, in the database.

Windows filesystem notifications are affected by permissions, filesystem types, large numbers of changes, and operating system event buffers.

Changeker does not guarantee that every change will be recorded without omissions or in real time.

When a file is created during monitoring, Changeker stores a SHA-256 baseline. When a modification notification is received, it compares the current hash with the previously stored value.

If the hash differs, Changeker records a `hash_changed` event in the history.

For files that already have a stored SHA-256 hash, a manual rescan also triggers a hash comparison when the file size or modification time has changed.

Files for which Changeker has never stored a previous hash may use the first observed hash as their new baseline. In such cases, the initial change cannot be compared against an earlier value.

If you need a baseline hash before monitoring begins, calculate the SHA-256 hash in Inspector first.

Changeker cannot completely prevent missed filesystem notifications or detect every case in which file contents change while the file size and modification time remain the same.

To verify whether file contents are identical, calculate the hash again in Inspector.

### Viewing History

- Select a file in the list and press `h`, or enter `:history`.
- You can also press `h` from Inspector.
- Records are displayed in reverse chronological order. Stored events show information about the state before and after a change.
- If the database does not exist or the file has not yet been observed, its previous history will not be available.

### Undo

With a file selected, press `u` or execute `:undo` to restore the most recent reversible timestamp or read-only attribute change recorded by Changeker.

You can also use `u` in Inspector, History, and Metadata Editor screens.

- Restoration is performed only when the current value matches the recorded "after" value of the change event.
- If the current value has changed since the event was recorded, for example due to an external modification, Changeker refuses to overwrite it.
- Undo operations are recorded as separate events and operations in the database. History marks the original event as having been undone.
- This Undo feature does not restore file names, file contents, deleted files, archive operations, or general ACL permission changes.
- Changeker does not back up file contents, so it cannot restore deleted files or previous file contents.

## 9. Metadata Editor and Timestamp Shortcuts

Select a file and press `e`. Use the arrow keys to select an item and press `Enter`.

The available items are:

- Creation time
- Last modification time
- Last access time
- File name
- Read-only attribute

### Timestamp Input

In the editing input field, the accepted input format and available shortcuts are displayed directly below the field.

For timestamps, the interface indicates the `YYYY-MM-DD HH:MM:SS` format. It also displays shortcuts for entering the current time or copying another timestamp when editing creation or modification times.

File name, read-only, and path input fields also display the formats accepted for each operation.

When entering a timestamp manually, use the following local-time format:

```text
YYYY-MM-DD HH:MM:SS
Example: 2026-12-05 15:30:00
```

When the input prompt is empty, pressing one of the shortcuts below inserts the corresponding value into the field.

Review the value and press `Enter` to apply it.

| Target Field | Input | Result |
| --- | --- | --- |
| Creation time | `N` | Current time |
| Modification time | `N` | Current time |
| Access time | `N` | Current time |
| Creation time | `M` | Copy the current modification time |
| Modification time | `C` | Copy the current creation time |

Shortcuts are available only when their meaning is applicable to the selected field.

The bottom of the screen displays the copy shortcuts supported by the current input.

`M` and `C` are shortcuts for copying values between metadata fields; they do not refer to the file name.

### Editing Other Properties

- **File Name**: Enter a new file name only. Changing the file path is not allowed. Characters that are invalid in Windows file names and names that already exist are rejected.
- **Read-only**: Enter `y` to enable the attribute or `n` to disable it. The input field initially suggests the opposite of the current value.

Changeker records the value before the change and then records the value confirmed by the operating system after applying it.

If an operation fails due to permissions, filesystem limitations, or Windows API restrictions, an error message is displayed.

Editing internal file metadata, such as photo EXIF information or document author information, has not yet been implemented.

## 10. Archive Inspection, Creation, and Extraction

### Archive Creation Shortcuts

Select the file or folder you want to archive and press the corresponding key.

Review the suggested output path and press `Enter` to start the operation.

| Key | Operation |
| --- | --- |
| `c` | Create a ZIP archive |
| `z` | Compress the selected single file using GZIP |
| `t` | Create a TAR archive |
| `T` | Create a TAR.GZ archive |

GZIP is intended for a single file.

To archive a folder, use ZIP, TAR, or TAR.GZ.

If an output file with the same name already exists, Changeker will not overwrite it.

### Inspecting and Extracting Archives

Supported ZIP, TAR, and GZIP files can be inspected in Inspector to view their internal structures.

To extract an archive, select the file, press `x`, review the output path, and press `Enter`.

Safety restrictions:

- The output location must be a new or empty folder.
- Existing files are never overwritten.
- ZIP/TAR path traversal and symbolic links are blocked. TAR entries that are not regular files or directories are not extracted.
- Extraction is limited to a maximum of 10,000 entries and a maximum uncompressed size of 2 GiB.
- Files are first extracted into a temporary folder and moved to the output location only after successful extraction.
- If an archive is corrupted or exceeds the safety limits, the operation is stopped and temporary results are cleaned up.

Archive creation currently supports ZIP, GZIP, TAR, and TAR.GZ.

Creation of other formats, such as RAR and 7z, is not supported. Inspection and extraction support is also limited depending on the format.

## 11. Command Palette and Language Settings

Press `:` and enter a command, then press `Enter`.

The leading colon is optional. For example, `lang ko` and `:lang ko` perform the same operation.

| Command | Function |
| --- | --- |
| `:lang ko` | Switch to Korean and save the setting in the database |
| `:lang en` | Switch to English and save the setting in the database |
| `:exit`, `:quit`, `:q` | Exit Changeker |
| `:help` | Open keyboard help |
| `:status` | Display the language, current folder, item count, monitoring status, and database location |
| `:refresh` | Refresh the current folder listing |
| `:version` | Display the application version |
| `:search` | Open the search input |
| `:inspect` | Inspect the selected file |
| `:history` | View the selected file's history |
| `:undo` | Undo the most recent supported property change |
| `:mark 1` | Save the current folder in slot 1 (1–5) |
| `:slot 1` | Navigate to the folder saved in slot 1 |
| `:scan` | Index the current root |
| `:watch`, `:unwatch` | Start or stop monitoring |
| `:watch-add` | Register the current folder as an additional monitoring root |
| `:watch-remove` | Remove the active monitoring root |
| `:watch-list` | Open the list of registered monitoring roots |
| `:watch-next` | Navigate to the next active monitoring root |
| `:backup` | Back up the database |
| `:restore` | Start the database restoration procedure |
| `:integrity` | Check database integrity |

A new installation uses Korean as its default language.

The `:lang` setting is stored in the database and remains in effect the next time Changeker is launched.

In Korean mode, common input errors, operating system file errors, and database/archive-related errors are displayed in Korean.

Unique values such as file paths and file format names may remain in their original form.

## 12. Database, Backup, and Restoration

Default database location:

```text
%LOCALAPPDATA%\Changeker\changeker.sqlite3
```

The database contains approximately the following types of information:

- File identifiers, current paths, and observed file properties
- Observed file paths and timestamped snapshots
- Events such as creation, deletion, renaming, and property changes
- Hash records for different algorithms
- Operations performed and their results
- Scan execution information, language settings, and folder slots
- Supported Undo operations and links between original and reversal events

### Backup and Restoration

- `b` or `:backup`: Creates a SQLite backup in `%LOCALAPPDATA%\Changeker\backups`.
- `r` or `:restore`: Prompts you to enter a backup file path, then requires you to enter `RESTORE` exactly to confirm the operation.
- `:integrity`: Checks the SQLite integrity of the current database.

Restoration replaces the current database with the data from the selected backup.

Keep a separate copy of your latest backup before restoring.

Changeker checks the integrity of the backup file before restoration and performs another database check after restoration.

History accumulated in the database after the backup was created will be lost unless it is also present in the restored backup.

## 13. Architecture and Technologies

Changeker is a single Windows TUI executable built with Rust 2021. It does not use a web browser interface.

The main modules are:

| File | Responsibility |
| --- | --- |
| `src/main.rs` | Application startup and shutdown, terminal mode transitions, and startup error output |
| `src/app.rs` | Application state, keyboard handling, screen navigation, commands, and file operation workflows |
| `src/tui.rs` | Ratatui-based terminal interface, help screen, status line, and shortcut display |
| `src/database.rs` | SQLite schema, file states, history, settings, and backup management |
| `src/model.rs` | File list items and filesystem snapshot models |
| `src/analysis.rs` | File format detection, hash calculation, and inspection result construction |
| `src/operations.rs` | Timestamp and read-only attribute editing, renaming, archive creation, and extraction |
| `src/watcher.rs` | Windows folder change notification monitoring |

Major libraries include:

- Ratatui/Crossterm — TUI rendering and keyboard input
- rusqlite — SQLite database operations
- notify — File monitoring
- infer — File format signature detection
- SHA/MD5 libraries — Hash calculation
- zip/tar/flate2 — Archive operations

Windows file timestamp modifications use the Windows file API.

## 14. Current Scope and Limitations — Please Read

Changeker is a continuously evolving tool. The following capabilities are not guaranteed:

- Changeker does not recover historical events that occurred before a file was first observed.
- Changeker does not back up file contents, so it cannot recover deleted files or previous versions of file contents.
- Changeker does not guarantee that every monitoring notification will be received. Hash calculation is required to determine whether file contents have changed.
- Search operates within the current folder tree. Multiple monitoring roots can receive notifications simultaneously, but Changeker does not perform a single global search across files in every unmonitored root.
- Changeker cannot read or edit the internal structures and metadata of every file format. Format detection and archive support are limited to the supported libraries and formats.
- Editing format-specific metadata, such as photo EXIF information or document author information, is not supported.
- Full ACL permission editing, ownership changes, administrator privilege escalation, and historical event playback using the Windows USN Journal have not been implemented.
- Undo is limited to specific metadata changes. It does not reverse renaming, content changes, deletion, or archive operations.
- Reading, writing, or monitoring may fail depending on file permissions, filesystem characteristics, or operating system restrictions. Changeker does not bypass permissions or automatically request administrator privileges.
- Filesystem timestamp accuracy and display resolution may vary depending on the filesystem.
- The TUI is adjusted to work in small terminal windows, but extremely narrow windows may hide some shortcuts and detailed information or require scrolling.
- System path warnings are intended to prevent accidental operations in known Windows system and program directories. They do not replace file access permissions or system protection mechanisms.

Before modifying system files or performing large-scale edits, create a backup and test the operation on non-essential files first.

## 15. Development, Testing, and Distribution

### Development Environment

Regular users running the executable do not need the following tools.

To build Changeker from source, the development environment requires Rust stable and a Windows GNU linker.

The development environment for this project uses MSYS2 MINGW64 GCC.

```powershell
cargo test --locked
cargo clippy --all-targets --locked -- -D warnings
cargo build --release --locked
```

### Creating a Distribution Package

Run the following command from the project directory.

The script performs tests, a Release build, ZIP creation, and SHA-256 checksum generation.

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File .\package-release.ps1
```

`ExecutionPolicy Bypass` applies only to that PowerShell process.

The default output directory is `dist`.

If a ZIP file for the same version already exists, the script stops rather than overwriting it.

The package includes the Windows executable, launcher, documentation, Cargo files, and Rust source code.

When distributing Changeker externally, provide the ZIP file together with its `.sha256` checksum and verify the checksum.

No source license has currently been specified. If you intend to allow public reuse, modification, or redistribution, you must choose a license first.

Before public distribution, also review dependency licenses and Windows code signing.

## 16. Quick Start Example

```text
1. Launch Changeker.
2. Press g, enter D:\Work, and press Enter.
3. Press s to index the folder tree in the database.
4. Press / and search for ext:png or name:report.
5. Select a file and press Enter or i to inspect it.
6. Press h to view history or e to edit properties.
7. If you make a mistake while editing a supported property, press u to safely undo it.
8. In a frequently used folder, press Ctrl+1 to save it in a slot and Alt+1 to open it again.
9. Press b to create a backup of the Changeker database.
```

If you need previous versions of file contents, Changeker's history alone is not sufficient.

Use a separate backup application or a version control and backup policy alongside Changeker.

### Notice: This document was automatically generated using AI.
