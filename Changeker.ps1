param([switch]$SelfTest)

$ErrorActionPreference = 'Stop'

$script:HistoryPath = Join-Path $env:LOCALAPPDATA 'Changeker\history.jsonl'
$script:CurrentPath = (Get-Location).Path
$script:ViewMode = 'browse'
$script:Items = @()
$script:SelectedIndex = 0
$script:Status = 'Ready'
$script:SearchRoot = $null
$script:LastScanFailed = $false

function Write-FitLine {
    param([string]$Text, [ConsoleColor]$Color = [ConsoleColor]::Gray)
    $width = [Math]::Max(1, [Console]::WindowWidth - 1)
    if ($Text.Length -gt $width) { $Text = $Text.Substring(0, $width) }
    Write-Host $Text -ForegroundColor $Color
}

function Add-HistoryEvent {
    param(
        [string]$Kind,
        [string]$Path,
        $Before = $null,
        $After = $null,
        [string]$Details = ''
    )

    $parent = Split-Path -Parent $script:HistoryPath
    if (-not (Test-Path -LiteralPath $parent)) {
        New-Item -ItemType Directory -Path $parent -Force | Out-Null
    }

    $event = [ordered]@{
        time = [DateTime]::UtcNow.ToString('o')
        kind = $Kind
        path = $Path
        before = $Before
        after = $After
        details = $Details
    }
    $line = $event | ConvertTo-Json -Compress -Depth 6
    Add-Content -LiteralPath $script:HistoryPath -Value $line -Encoding UTF8
}

function Get-FileSignature {
    param([System.IO.FileInfo]$File)
    return '{0}|{1}|{2}' -f $File.Length, $File.LastWriteTimeUtc.Ticks, [int]$File.Attributes
}

function Get-DirectoryItems {
    param([string]$Path, [switch]$RecursiveFiles)
    $script:LastScanFailed = $false
    try {
        if ($RecursiveFiles) {
            return @(Get-ChildItem -LiteralPath $Path -File -Force -Recurse -ErrorAction Stop |
                Sort-Object FullName)
        }
        return @(Get-ChildItem -LiteralPath $Path -Force -ErrorAction Stop |
            Sort-Object @{ Expression = { -not $_.PSIsContainer } }, Name)
    }
    catch {
        $script:LastScanFailed = $true
        $script:Status = 'Cannot read path: {0}' -f $_.Exception.Message
        return @()
    }
}

function Set-BrowsePath {
    param([string]$Path)
    try {
        $resolved = (Resolve-Path -LiteralPath $Path -ErrorAction Stop).Path
        if (-not (Test-Path -LiteralPath $resolved -PathType Container)) {
            throw 'Not a directory.'
        }
        $script:CurrentPath = $resolved
        $script:ViewMode = 'browse'
        $script:SearchRoot = $null
        $script:Items = @(Get-DirectoryItems -Path $resolved)
        $script:SelectedIndex = 0
        $script:Status = '{0} item(s)' -f $script:Items.Count
    }
    catch {
        $script:Status = 'Cannot open directory: {0}' -f $_.Exception.Message
    }
}

function Get-DetectedFormat {
    param([string]$Path)
    $extension = [IO.Path]::GetExtension($Path).ToLowerInvariant()
    $format = 'Unknown'
    $bytes = New-Object byte[] 16
    $stream = $null
    try {
        $stream = [IO.File]::Open($Path, [IO.FileMode]::Open, [IO.FileAccess]::Read, [IO.FileShare]::ReadWrite)
        $count = $stream.Read($bytes, 0, $bytes.Length)
        if ($count -ge 8 -and $bytes[0] -eq 0x89 -and $bytes[1] -eq 0x50 -and $bytes[2] -eq 0x4E -and $bytes[3] -eq 0x47) {
            $format = 'PNG image'
        }
        elseif ($count -ge 3 -and $bytes[0] -eq 0xFF -and $bytes[1] -eq 0xD8 -and $bytes[2] -eq 0xFF) {
            $format = 'JPEG image'
        }
        elseif ($count -ge 4 -and $bytes[0] -eq 0x25 -and $bytes[1] -eq 0x50 -and $bytes[2] -eq 0x44 -and $bytes[3] -eq 0x46) {
            $format = 'PDF document'
        }
        elseif ($count -ge 4 -and $bytes[0] -eq 0x50 -and $bytes[1] -eq 0x4B -and $bytes[2] -in @(0x03, 0x05, 0x07)) {
            $format = 'ZIP archive'
        }
        elseif ($count -ge 2 -and $bytes[0] -eq 0x1F -and $bytes[1] -eq 0x8B) {
            $format = 'GZIP archive'
        }
        elseif ($count -ge 2 -and $bytes[0] -eq 0x4D -and $bytes[1] -eq 0x5A) {
            $format = 'Windows executable'
        }
        elseif ($count -ge 4 -and $bytes[0] -eq 0x7F -and $bytes[1] -eq 0x45 -and $bytes[2] -eq 0x4C -and $bytes[3] -eq 0x46) {
            $format = 'ELF executable'
        }
        elseif ($count -ge 4 -and $bytes[0] -eq 0x52 -and $bytes[1] -eq 0x49 -and $bytes[2] -eq 0x46 -and $bytes[3] -eq 0x46) {
            $format = 'RIFF media'
        }
    }
    catch {
        return [pscustomobject]@{ Format = 'Unreadable'; Extension = $extension; Match = 'Unable to inspect file signature' }
    }
    finally {
        if ($null -ne $stream) { $stream.Dispose() }
    }

    $knownExtensions = @{
        'PNG image' = @('.png')
        'JPEG image' = @('.jpg', '.jpeg')
        'PDF document' = @('.pdf')
        'ZIP archive' = @('.zip', '.docx', '.xlsx', '.pptx', '.jar', '.apk')
        'GZIP archive' = @('.gz', '.tgz')
        'Windows executable' = @('.exe', '.dll', '.sys')
        'ELF executable' = @('.elf', '')
        'RIFF media' = @('.wav', '.avi', '.webp')
    }
    $match = 'Unknown'
    if ($knownExtensions.ContainsKey($format)) {
        if ($extension -in $knownExtensions[$format]) { $match = 'Yes' } else { $match = 'No' }
    }
    return [pscustomobject]@{ Format = $format; Extension = $extension; Match = $match }
}

function Show-Inspector {
    param([System.IO.FileInfo]$File)
    try {
        $File.Refresh()
        $format = Get-DetectedFormat -Path $File.FullName
        $hash = (Get-FileHash -LiteralPath $File.FullName -Algorithm SHA256 -ErrorAction Stop).Hash
        Clear-Host
        Write-FitLine 'Changeker / File Inspector' Cyan
        Write-FitLine ('-' * [Math]::Min(48, [Console]::WindowWidth - 1)) DarkGray
        Write-FitLine ('Name:         {0}' -f $File.Name) White
        Write-FitLine ('Path:         {0}' -f $File.FullName)
        Write-FitLine ('Size:         {0:N0} bytes' -f $File.Length)
        Write-FitLine ('Type:         {0}' -f $format.Format)
        Write-FitLine ('Extension:    {0}' -f $format.Extension)
        Write-FitLine ('Extension OK: {0}' -f $format.Match)
        Write-FitLine ('Created:      {0:o}' -f $File.CreationTime)
        Write-FitLine ('Modified:     {0:o}' -f $File.LastWriteTime)
        Write-FitLine ('Accessed:     {0:o}' -f $File.LastAccessTime)
        Write-FitLine ('Attributes:   {0}' -f $File.Attributes)
        Write-FitLine ('SHA-256:      {0}' -f $hash) Yellow

        if ($format.Format -eq 'ZIP archive') {
            try {
                Add-Type -AssemblyName System.IO.Compression.FileSystem -ErrorAction Stop
                $archive = [IO.Compression.ZipFile]::OpenRead($File.FullName)
                try {
                    Write-FitLine ('ZIP entries:  {0}' -f $archive.Entries.Count) Cyan
                    foreach ($entry in ($archive.Entries | Select-Object -First 12)) {
                        Write-FitLine ('  {0} ({1:N0} bytes)' -f $entry.FullName, $entry.Length)
                    }
                    if ($archive.Entries.Count -gt 12) {
                        Write-FitLine ('  ... and {0} more' -f ($archive.Entries.Count - 12)) DarkGray
                    }
                }
                finally { $archive.Dispose() }
            }
            catch {
                Write-FitLine ('ZIP error: {0}' -f $_.Exception.Message) Red
            }
        }
    }
    catch {
        Clear-Host
        Write-FitLine ('Inspection failed: {0}' -f $_.Exception.Message) Red
    }
    Write-FitLine ''
    Write-FitLine 'H: calculate another hash (MD5/SHA1/SHA256/SHA512)   Enter/Esc: back' DarkGray
    $key = [Console]::ReadKey($true)
    if ($key.Key -eq [ConsoleKey]::H) {
        $algorithm = Read-Host 'Algorithm (MD5, SHA1, SHA256, SHA512)'
        if ($algorithm -in @('MD5', 'SHA1', 'SHA256', 'SHA512')) {
            try {
                $value = (Get-FileHash -LiteralPath $File.FullName -Algorithm $algorithm -ErrorAction Stop).Hash
                $script:Status = '{0}: {1}' -f $algorithm, $value
            }
            catch { $script:Status = 'Hash failed: {0}' -f $_.Exception.Message }
        }
        else { $script:Status = 'Unsupported hash algorithm.' }
    }
}

function Show-History {
    param([string]$Path)
    Clear-Host
    Write-FitLine 'Changeker / Change History' Cyan
    Write-FitLine $Path DarkGray
    Write-FitLine ''
    if (-not (Test-Path -LiteralPath $script:HistoryPath)) {
        Write-FitLine 'No history yet. Changeker records changes from the first observed event.' Yellow
    }
    else {
        $events = @()
        foreach ($line in (Get-Content -LiteralPath $script:HistoryPath -ErrorAction Stop)) {
            if ([string]::IsNullOrWhiteSpace($line)) { continue }
            try {
                $event = $line | ConvertFrom-Json -ErrorAction Stop
                if ($event.path -eq $Path -or $event.details -like ('*' + $Path + '*')) { $events += $event }
            }
            catch { }
        }
        if ($events.Count -eq 0) { Write-FitLine 'No recorded events for this path.' Yellow }
        foreach ($event in ($events | Select-Object -Last 20)) {
            Write-FitLine ('{0}  {1}  {2}' -f $event.time, $event.kind, $event.details)
        }
    }
    Write-FitLine ''
    Write-FitLine 'Enter/Esc: back' DarkGray
    [void][Console]::ReadKey($true)
}

function Invoke-Edit {
    param([System.IO.FileInfo]$File)
    Clear-Host
    Write-FitLine 'Changeker / Safe Metadata Editor' Cyan
    Write-FitLine ('File: {0}' -f $File.FullName)
    Write-FitLine '1  Change last-write time'
    Write-FitLine '2  Change creation time'
    Write-FitLine '3  Rename file'
    Write-FitLine 'Esc  Cancel'
    $choice = [Console]::ReadKey($true)
    try {
        $File.Refresh()
        if ($choice.Key -eq [ConsoleKey]::D1 -or $choice.Key -eq [ConsoleKey]::NumPad1) {
            $before = $File.LastWriteTime.ToString('o')
            $value = Read-Host 'New time (example: 2026-12-05 15:30:00)'
            $date = [DateTime]::Parse($value, [Globalization.CultureInfo]::CurrentCulture)
            $File.LastWriteTime = $date
            $File.Refresh()
            Add-HistoryEvent -Kind 'metadata_changed' -Path $File.FullName -Before @{ lastWriteTime = $before } -After @{ lastWriteTime = $File.LastWriteTime.ToString('o') } -Details 'Last-write time edited'
            $script:Status = 'Last-write time updated.'
        }
        elseif ($choice.Key -eq [ConsoleKey]::D2 -or $choice.Key -eq [ConsoleKey]::NumPad2) {
            $before = $File.CreationTime.ToString('o')
            $value = Read-Host 'New time (example: 2026-12-05 15:30:00)'
            $date = [DateTime]::Parse($value, [Globalization.CultureInfo]::CurrentCulture)
            $File.CreationTime = $date
            $File.Refresh()
            Add-HistoryEvent -Kind 'metadata_changed' -Path $File.FullName -Before @{ creationTime = $before } -After @{ creationTime = $File.CreationTime.ToString('o') } -Details 'Creation time edited'
            $script:Status = 'Creation time updated.'
        }
        elseif ($choice.Key -eq [ConsoleKey]::D3 -or $choice.Key -eq [ConsoleKey]::NumPad3) {
            $newName = Read-Host 'New file name (without a path)'
            if ([string]::IsNullOrWhiteSpace($newName) -or $newName -match '[\\/:*?"<>|]') {
                throw 'Enter a valid file name without path separators.'
            }
            $newPath = Join-Path $File.DirectoryName $newName
            if (Test-Path -LiteralPath $newPath) { throw 'A file already exists with that name.' }
            $oldPath = $File.FullName
            Rename-Item -LiteralPath $oldPath -NewName $newName -ErrorAction Stop
            Add-HistoryEvent -Kind 'renamed' -Path $newPath -Before @{ path = $oldPath } -After @{ path = $newPath } -Details 'Renamed in Changeker'
            $script:Status = 'File renamed.'
        }
        else { return }
    }
    catch { $script:Status = 'Edit failed: {0}' -f $_.Exception.Message }
    Set-BrowsePath -Path $script:CurrentPath
}

function Start-FolderWatch {
    param([string]$Root)
    $script:Status = 'Watching {0} (press Q to stop)' -f $Root
    $known = @{}
    try {
        foreach ($file in (Get-DirectoryItems -Path $Root -RecursiveFiles)) {
            $known[$file.FullName] = Get-FileSignature -File $file
        }
        if ($script:LastScanFailed) { throw $script:Status }
    }
    catch {
        $script:Status = 'Initial scan failed: {0}' -f $_.Exception.Message
        return
    }
    Add-HistoryEvent -Kind 'watch_started' -Path $Root -Details 'Initial snapshot captured; earlier history is unavailable'
    $script:Status = 'Watching {0} files; press Q to stop' -f $known.Count
    while ($true) {
        Clear-Host
        Write-FitLine 'Changeker / Folder Watch' Cyan
        Write-FitLine ('Root: {0}' -f $Root)
        Write-FitLine ('Tracking {0} files. Poll interval: 2 seconds.' -f $known.Count)
        Write-FitLine 'Events are recorded from this watch session onward.'
        Write-FitLine ''
        Write-FitLine $script:Status Yellow
        Write-FitLine ''
        Write-FitLine 'Q: stop watching' DarkGray
        if ([Console]::KeyAvailable) {
            $key = [Console]::ReadKey($true)
            if ($key.Key -eq [ConsoleKey]::Q -or $key.Key -eq [ConsoleKey]::Escape) { break }
        }
        Start-Sleep -Seconds 2
        try {
            $current = @{}
            foreach ($file in (Get-DirectoryItems -Path $Root -RecursiveFiles)) {
                $current[$file.FullName] = Get-FileSignature -File $file
                if (-not $known.ContainsKey($file.FullName)) {
                    Add-HistoryEvent -Kind 'created' -Path $file.FullName -After @{ size = $file.Length; modified = $file.LastWriteTimeUtc.ToString('o') } -Details 'Detected by folder watch'
                    $script:Status = 'Created: {0}' -f $file.FullName
                }
                elseif ($known[$file.FullName] -ne $current[$file.FullName]) {
                    Add-HistoryEvent -Kind 'changed' -Path $file.FullName -Before @{ signature = $known[$file.FullName] } -After @{ signature = $current[$file.FullName] } -Details 'Size, timestamp, or attributes changed'
                    $script:Status = 'Changed: {0}' -f $file.FullName
                }
            }
            if ($script:LastScanFailed) {
                $script:Status = 'Incomplete scan; history was not updated. {0}' -f $script:Status
                continue
            }
            foreach ($oldPath in @($known.Keys)) {
                if (-not $current.ContainsKey($oldPath)) {
                    Add-HistoryEvent -Kind 'deleted_or_moved' -Path $oldPath -Before @{ signature = $known[$oldPath] } -Details 'Path no longer exists; move is not distinguished from deletion'
                    $script:Status = 'Removed: {0}' -f $oldPath
                }
            }
            $known = $current
        }
        catch { $script:Status = 'Watch scan failed: {0}' -f $_.Exception.Message }
    }
    Add-HistoryEvent -Kind 'watch_stopped' -Path $Root -Details 'Folder watch stopped by user'
    $script:Status = 'Watch stopped.'
}

function Show-MainScreen {
    Clear-Host
    $location = if ($script:ViewMode -eq 'search') { 'Search: {0}' -f $script:SearchRoot } else { $script:CurrentPath }
    Write-FitLine ('Changeker  |  {0}' -f $location) Cyan
    Write-FitLine ('{0} item(s)   |   History: {1}' -f $script:Items.Count, $script:HistoryPath) DarkGray
    Write-FitLine ('-' * [Math]::Min(70, [Console]::WindowWidth - 1)) DarkGray
    $height = [Math]::Max(3, [Console]::WindowHeight - 8)
    if ($script:Items.Count -eq 0) { Write-FitLine 'No items found.' Yellow }
    else {
        $start = [Math]::Max(0, $script:SelectedIndex - [Math]::Floor($height / 2))
        $end = [Math]::Min($script:Items.Count - 1, $start + $height - 1)
        for ($i = $start; $i -le $end; $i++) {
            $item = $script:Items[$i]
            $kind = if ($item.PSIsContainer) { '[DIR] ' } else { '       ' }
            $size = if ($item.PSIsContainer) { '' } else { '{0,12:N0} ' -f $item.Length }
            $line = '{0}{1}{2}{3}' -f $kind, $size, $item.Name, $(if ($item.PSIsContainer) { '\' } else { '' })
            $color = if ($i -eq $script:SelectedIndex) { 'White' } elseif ($item.PSIsContainer) { 'Cyan' } else { 'Gray' }
            if ($i -eq $script:SelectedIndex) { $line = '> ' + $line }
            Write-FitLine -Text $line -Color ([ConsoleColor]::$color)
        }
    }
    Write-FitLine ''
    Write-FitLine $script:Status Yellow
    Write-FitLine '↑/↓ select  Enter open/inspect  Backspace parent  / search  I inspect  H history  E edit  W watch  Q quit' DarkGray
}

function Invoke-SelfTest {
    $originalHistoryPath = $script:HistoryPath
    $tempRoot = Join-Path ([IO.Path]::GetTempPath()) ('Changeker-test-' + [Guid]::NewGuid().ToString('N'))
    try {
        New-Item -ItemType Directory -Path $tempRoot -Force | Out-Null
        $script:HistoryPath = Join-Path $tempRoot 'history.jsonl'

        $pngPath = Join-Path $tempRoot 'sample.png'
        [IO.File]::WriteAllBytes($pngPath, [byte[]]@(0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A))
        $pngFormat = Get-DetectedFormat -Path $pngPath
        if ($pngFormat.Format -ne 'PNG image' -or $pngFormat.Match -ne 'Yes') {
            throw 'PNG signature detection failed.'
        }

        $wrongExtension = Join-Path $tempRoot 'renamed.txt'
        Copy-Item -LiteralPath $pngPath -Destination $wrongExtension
        $mismatch = Get-DetectedFormat -Path $wrongExtension
        if ($mismatch.Format -ne 'PNG image' -or $mismatch.Match -ne 'No') {
            throw 'Extension mismatch detection failed.'
        }

        $hashes = @('MD5', 'SHA1', 'SHA256', 'SHA512')
        foreach ($algorithm in $hashes) {
            $result = Get-FileHash -LiteralPath $pngPath -Algorithm $algorithm -ErrorAction Stop
            if ([string]::IsNullOrWhiteSpace($result.Hash)) { throw ('{0} hash failed.' -f $algorithm) }
        }

        $items = @(Get-DirectoryItems -Path $tempRoot)
        if ($script:LastScanFailed -or $items.Count -lt 2) { throw 'Directory listing failed.' }

        Add-HistoryEvent -Kind 'self_test' -Path $pngPath -Before @{ size = 0 } -After @{ size = 8 } -Details 'History round-trip test'
        $saved = Get-Content -LiteralPath $script:HistoryPath -Raw | ConvertFrom-Json -ErrorAction Stop
        if ($saved.kind -ne 'self_test' -or $saved.path -ne $pngPath) { throw 'History persistence test failed.' }

        Write-Host 'Changeker self-test passed: format detection, extension mismatch, four hashes, listing, and history persistence.'
    }
    finally {
        $script:HistoryPath = $originalHistoryPath
        if (Test-Path -LiteralPath $tempRoot) {
            Remove-Item -LiteralPath $tempRoot -Recurse -Force
        }
    }
}

function Invoke-SelectedItem {
    if ($script:Items.Count -eq 0 -or $script:SelectedIndex -ge $script:Items.Count) { return }
    $item = $script:Items[$script:SelectedIndex]
    if ($item.PSIsContainer) { Set-BrowsePath -Path $item.FullName }
    else { Show-Inspector -File $item }
}

if ($SelfTest) {
    Invoke-SelfTest
    exit 0
}

Set-BrowsePath -Path $script:CurrentPath
while ($true) {
    Show-MainScreen
    $key = [Console]::ReadKey($true)
    if ($key.Key -eq [ConsoleKey]::Q) { break }
    elseif ($key.Key -eq [ConsoleKey]::UpArrow) {
        if ($script:SelectedIndex -gt 0) { $script:SelectedIndex-- }
    }
    elseif ($key.Key -eq [ConsoleKey]::DownArrow) {
        if ($script:SelectedIndex -lt ($script:Items.Count - 1)) { $script:SelectedIndex++ }
    }
    elseif ($key.Key -eq [ConsoleKey]::Enter) { Invoke-SelectedItem }
    elseif ($key.Key -eq [ConsoleKey]::Backspace) {
        if ($script:ViewMode -eq 'search') { Set-BrowsePath -Path $script:CurrentPath }
        else {
            $parent = Split-Path -Parent $script:CurrentPath
            if (-not [string]::IsNullOrEmpty($parent)) { Set-BrowsePath -Path $parent }
        }
    }
    elseif ($key.KeyChar -eq '/') {
        $query = Read-Host 'Search name (current folder and descendants)'
        if (-not [string]::IsNullOrWhiteSpace($query)) {
            $script:SearchRoot = $script:CurrentPath
            $script:ViewMode = 'search'
            $script:Items = @(Get-DirectoryItems -Path $script:SearchRoot -RecursiveFiles |
                Where-Object { $_.Name -like ('*' + $query + '*') })
            $script:SelectedIndex = 0
            if (-not $script:LastScanFailed) {
                $script:Status = 'Search returned {0} file(s).' -f $script:Items.Count
            }
        }
    }
    elseif ($key.Key -eq [ConsoleKey]::I) {
        if ($script:Items.Count -gt 0 -and -not $script:Items[$script:SelectedIndex].PSIsContainer) {
            Show-Inspector -File $script:Items[$script:SelectedIndex]
        }
    }
    elseif ($key.Key -eq [ConsoleKey]::H) {
        if ($script:Items.Count -gt 0) { Show-History -Path $script:Items[$script:SelectedIndex].FullName }
    }
    elseif ($key.Key -eq [ConsoleKey]::E) {
        if ($script:Items.Count -gt 0 -and -not $script:Items[$script:SelectedIndex].PSIsContainer) {
            Invoke-Edit -File $script:Items[$script:SelectedIndex]
        }
    }
    elseif ($key.Key -eq [ConsoleKey]::W) { Start-FolderWatch -Root $script:CurrentPath }
}

Write-Host 'Changeker closed.'
$param:Invalid = $null
