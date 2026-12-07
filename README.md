# Changeker

**Changeker**는 Windows 환경에서 파일을 검사하고 관리하며 관련 기록을 추적할 수 있는 터미널 기반 TUI 프로그램입니다.

파일 분석, 압축 파일 관리, 디렉터리 검색 및 파일 시스템 변경 사항 모니터링 등의 기능을 제공합니다. 프로그램 데이터는 SQLite를 사용하여 로컬에 저장됩니다.

## 목차

- [주요 기능](#주요-기능)
- [시작하기](#시작하기)
- [데이터 저장 위치](#데이터-저장-위치)
- [주의사항](#주의사항)
- [사용 설명서](#사용-설명서)
- [기술 스택](#기술-스택)
- [License](#license)

---

## 주요 기능

- **파일 검사** — 파일 정보, 크기, 형식 및 MIME 유형 확인
- **해시 계산** — MD5, SHA-1, SHA-256, SHA-512 해시 계산
- **파일 관리** — 지원되는 파일 메타데이터 및 속성 확인과 수정
- **압축 파일 관리** — 지원되는 압축 파일 탐색, 생성 및 해제
- **디렉터리 검색** — 디렉터리 검색, 인덱싱 및 모니터링
- **기록 관리** — 파일 관련 정보와 지원되는 작업 기록 저장
- **데이터베이스 관리** — 프로그램 데이터 백업 및 복원
- **다국어 인터페이스** — 한국어 및 영어 전환 지원
- **키보드 조작** — 키보드 단축키와 명령어 팔레트를 통한 인터페이스 탐색

## 시작하기

### Changeker 실행

1. Changeker 프로젝트 폴더를 엽니다.
2. 바탕화면의 바로가기 또는 `Run Changeker.cmd`를 더블클릭합니다.
3. 터미널에서 Changeker가 실행됩니다.

패키징된 프로그램을 사용하는 경우 Rust 또는 MSYS2를 별도로 설치할 필요가 없습니다.

자세한 실행 방법은 [HowToUse.md](HowToUse.md)를 참고하세요.

## 데이터 저장 위치

Changeker는 SQLite 데이터베이스를 사용하여 프로그램 데이터를 로컬에 저장합니다.

기본 데이터베이스 경로:

```text
%LOCALAPPDATA%\Changeker\changeker.sqlite3
```

데이터베이스에는 프로그램의 기록과 관리 정보가 저장됩니다. 원본 파일의 내용 자체를 복사하여 저장하지는 않습니다.

## 주의사항

- 파일의 메타데이터를 수정하거나 압축을 해제하기 전 중요한 파일은 별도로 백업하세요.
- 작업을 수행하기 전에 대상 파일과 디렉터리 경로를 반드시 확인하세요.
- 파일 모니터링은 운영체제 및 실행 환경에 따라 일부 변경 사항을 감지하지 못할 수 있습니다.
- Changeker는 파일 백업 또는 삭제된 파일 복구 프로그램이 아닙니다.
- Undo 기능은 일부 작업에만 지원되며 모든 변경 사항을 되돌릴 수 있는 것은 아닙니다.
- 압축 해제 시 경로 탐색 공격, 심볼릭 링크 및 기존 파일 덮어쓰기를 방지하기 위한 제한이 적용됩니다.
- 압축 해제는 최대 10,000개 항목과 총 2GiB의 압축 해제 크기로 제한됩니다.
- 저장된 기록의 손실을 방지하기 위해 데이터베이스를 정기적으로 백업하세요.

## 사용 설명서

자세한 사용 방법, 키보드 단축키, 기능 설명 및 추가 안내는 다음 문서를 참고하세요.

- [HowToUse.md](HowToUse.md) — 전체 사용 설명서

## 기술 스택

| 구성 요소 | 기술 |
|---|---|
| 프로그래밍 언어 | Rust 2021 |
| 터미널 UI | Ratatui |
| 터미널 백엔드 | Crossterm |
| 데이터베이스 | SQLite |
| 파일 모니터링 | notify |
| 파일 형식 감지 | infer |
| 플랫폼 | Windows x64 |

---

## License

Changeker is licensed under the **GNU Affero General Public License v3.0 (AGPL-3.0)**.

-------------------------------------------------------------------------------------------------------------------------

# Changeker

**Changeker** is a terminal-based TUI (Text User Interface) application for inspecting and managing files, as well as tracking related records in Windows environments.

It provides features such as file analysis, archive management, directory searching, and file system change monitoring. Program data is stored locally using SQLite.

## Table of Contents

- [Key Features](#key-features)
- [Getting Started](#getting-started)
- [Data Storage Location](#data-storage-location)
- [Important Notes](#important-notes)
- [User Guide](#user-guide)
- [Technology Stack](#technology-stack)
- [License](#license)

---

## Key Features

- **File Inspection** — View file information, size, format, and MIME type.
- **Hash Calculation** — Calculate MD5, SHA-1, SHA-256, and SHA-512 hashes.
- **File Management** — View and modify supported file metadata and attributes.
- **Archive Management** — Browse, create, and extract supported archive formats.
- **Directory Search** — Search, index, and monitor directories.
- **Record Management** — Store file-related information and records of supported operations.
- **Database Management** — Back up and restore program data.
- **Multilingual Interface** — Switch between Korean and English.
- **Keyboard Navigation** — Navigate the interface using keyboard shortcuts and the command palette.

## Getting Started

### Launching Changeker

1. Open the Changeker project directory.
2. Double-click the desktop shortcut or `Run Changeker.cmd`.
3. Changeker will launch in the terminal.

If you are using the packaged application, you do not need to install Rust or MSYS2 separately.

For detailed instructions, see [HowToUse.md](HowToUse.md).

## Data Storage Location

Changeker uses an SQLite database to store program data locally.

Default database path:

```text
%LOCALAPPDATA%\Changeker\changeker.sqlite3
```

The database stores program records and management information. It does not copy or store the actual contents of original files.

## Important Notes

- Back up important files separately before modifying file metadata or extracting archives.
- Always verify the target file and directory paths before performing operations.
- File monitoring may fail to detect certain changes depending on the operating system and execution environment.
- Changeker is not a file backup or deleted-file recovery application.
- The Undo feature is supported only for certain operations and cannot reverse all changes.
- Archive extraction includes restrictions designed to prevent path traversal attacks, symbolic link abuse, and unintended file overwrites.
- Archive extraction is limited to a maximum of 10,000 entries and a total extracted size of 2 GiB.
- Back up the database regularly to prevent the loss of stored records.

## User Guide

For detailed instructions, keyboard shortcuts, feature descriptions, and additional information, refer to the following document:

- [HowToUse.md](HowToUse.md) — Complete User Guide

## Technology Stack

| Component | Technology |
|---|---|
| Programming Language | Rust 2021 |
| Terminal UI | Ratatui |
| Terminal Backend | Crossterm |
| Database | SQLite |
| File Monitoring | notify |
| File Type Detection | infer |
| Platform | Windows x64 |

---

## License

Changeker is licensed under the **GNU Affero General Public License v3.0 (AGPL-3.0)**.
