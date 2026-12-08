; Windows NSIS 설치·재설치·업데이트·제거 전 실행 중인 budu-mcp.exe 를 먼저 종료한다.
; AI 클라이언트(Claude · Codex · Antigravity)가 백그라운드로 budu-mcp.exe 를 잡고 있으면
; 덮어쓰기·삭제 시 파일 잠금 오류가 발생하므로, 설치 폴더($INSTDIR)의 바이너리만 경로 대조로 선종료한다.
; 다른 앱이 파일을 잡고 있어도 무관한 앱은 강제 종료하지 않으며, 제한 시간 내 잠금이 풀리지 않으면
; 설치·제거를 중단해 반쪽 제거를 막는다.

!macro BuduStopInstalledSidecar
  !define _BuduStopId ${__LINE__}
  Push $0
  Push $1

  ${If} ${FileExists} "$INSTDIR\budu-mcp.exe"
    ; Tauri 기본 NSIS 설치 프로그램은 x86 이므로 64비트 Windows 에서는 Sysnative 로 네이티브 64비트 PowerShell 을 연다.
    ${If} ${FileExists} "$WINDIR\Sysnative\WindowsPowerShell\v1.0\powershell.exe"
      StrCpy $0 "$WINDIR\Sysnative\WindowsPowerShell\v1.0\powershell.exe"
    ${Else}
      StrCpy $0 "$SYSDIR\WindowsPowerShell\v1.0\powershell.exe"
    ${EndIf}

    System::Call 'Kernel32::SetEnvironmentVariable(t "BUDU_MCP_PATH", t "$INSTDIR\budu-mcp.exe")'
    ; Get-Process 로 연 Process 객체의 핸들($x.Kill())로 직접 종료해 PID 재사용 오종료를 막고,
    ; 종료 직후 배타 열기(FileShare.None)로 파일 잠금 해제를 확인한다.
    nsExec::ExecToStack /TIMEOUT=10000 `"$0" -NoProfile -NonInteractive -WindowStyle Hidden -Command "$$ErrorActionPreference='SilentlyContinue';$$p=[IO.Path]::GetFullPath($$env:BUDU_MCP_PATH);$$d=(Get-Date).AddSeconds(3);while(1){if(!(Test-Path -LiteralPath $$p)){exit 0}foreach($$x in @(Get-Process -Name budu-mcp)){try{if($$x.Path -and [IO.Path]::GetFullPath($$x.Path) -ieq $$p){$$x.Kill()}}catch{}}try{$$s=[IO.File]::Open($$p,[IO.FileMode]::Open,[IO.FileAccess]::ReadWrite,[IO.FileShare]::None);$$s.Close();exit 0}catch{}if((Get-Date) -ge $$d){exit 1}Start-Sleep -Milliseconds 200}"`
    Pop $0
    Pop $1
    System::Call 'Kernel32::SetEnvironmentVariable(t "BUDU_MCP_PATH", p 0)'

    ${If} $0 != "0"
      IfSilent _budu_mcp_silent_${_BuduStopId} _budu_mcp_ui_${_BuduStopId}
      _budu_mcp_silent_${_BuduStopId}:
        !insertmacro WriteErrorToConsole "Failed to stop budu-mcp.exe in $INSTDIR. Close AI clients using Budu and try again.$\n"
        Pop $1
        Pop $0
        Abort
      _budu_mcp_ui_${_BuduStopId}:
        Pop $1
        Pop $0
        Abort "Failed to stop budu-mcp.exe. Close AI clients using Budu and try again."
    ${EndIf}
  ${EndIf}

  Pop $1
  Pop $0
  !undef _BuduStopId
!macroend

!macro NSIS_HOOK_PREINSTALL
  !insertmacro BuduStopInstalledSidecar
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  !insertmacro BuduStopInstalledSidecar
!macroend
