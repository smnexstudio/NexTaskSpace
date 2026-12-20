; NexTaskSpace installer hooks: ship the ntscli-task command-line client and offer to
; put it on this user's PATH (a checkbox page before the finish page).

!include nsDialogs.nsh
!include LogicLib.nsh

Var WbPathBox

; Taken here: inside a macro __FILEDIR__ names the generated installer's folder.
!define NTS_EXE "${__FILEDIR__}\..\target\release\ntscli-task.exe"

; ntscli-task.exe is built next to the app by beforeBuildCommand.
!macro NSIS_HOOK_POSTINSTALL
  CreateDirectory "$INSTDIR\bin"
  SetOutPath "$INSTDIR\bin"
  Delete "$INSTDIR\bin\wb.exe" ; its name before ntscli-task
  File "/oname=ntscli-task.exe" "${NTS_EXE}"
  SetOutPath "$INSTDIR"
!macroend

!macro NSIS_HOOK_PREFINISHPAGE
  Page custom WbPathPageCreate WbPathPageLeave
!macroend

; Tells open programs (Explorer, terminals) that PATH changed. The broadcast
; waits up to a second on every top-level window that doesn't answer, and
; some programs (an emulator, for one) own dozens that never do, so it can
; take minutes. It runs in a hidden PowerShell that the installer doesn't
; wait for: .NET sends the broadcast after removing a variable that isn't
; set, and nothing else changes. The installer window stays responsive.
; CreateProcess with CREATE_NO_WINDOW (0x08000000) gives it no console at
; all: Exec or -WindowStyle Hidden still flash one, because Windows 11
; hands new consoles to Windows Terminal, which ignores the hide request.
!if ${NSIS_PTR_SIZE} > 4
  !define NTS_SI_SIZE 104
  !define NTS_PI_SIZE 24
!else
  !define NTS_SI_SIZE 68
  !define NTS_PI_SIZE 16
!endif
; [Environment]::SetEnvironmentVariable('NTS_ENV_REFRESH', $null, 'User')
; as UTF-16LE base64, so the command line needs no inner quotes.
!define NTS_REFRESH_CMD "WwBFAG4AdgBpAHIAbwBuAG0AZQBuAHQAXQA6ADoAUwBlAHQARQBuAHYAaQByAG8AbgBtAGUAbgB0AFYAYQByAGkAYQBiAGwAZQAoACcATgBUAFMAXwBFAE4AVgBfAFIARQBGAFIARQBTAEgAJwAsACAAJABuAHUAbABsACwAIAAnAFUAcwBlAHIAJwApAA=="
!macro NTS_BROADCAST_ENV
  Push $0
  Push $1
  Push $2
  Push $3
  Push $4
  System::Call '*(i ${NTS_SI_SIZE}, &i${NTS_SI_SIZE}) p .r1'
  System::Call '*(&i${NTS_PI_SIZE}) p .r2'
  System::Call `kernel32::CreateProcessW(p 0, w '"$SYSDIR\WindowsPowerShell\v1.0\powershell.exe" -NoProfile -NonInteractive -EncodedCommand ${NTS_REFRESH_CMD}', p 0, p 0, i 0, i 0x08000000, p 0, p 0, p r1, p r2) i .r0`
  ${If} $0 <> 0
    System::Call '*$2(p .r3, p .r4)'
    System::Call 'kernel32::CloseHandle(p r3)'
    System::Call 'kernel32::CloseHandle(p r4)'
  ${EndIf}
  System::Free $1
  System::Free $2
  Pop $4
  Pop $3
  Pop $2
  Pop $1
  Pop $0
!macroend

; Takes $INSTDIR\bin out of the user's PATH. Leaves PATH alone when it is
; too long to edit safely.
!macro NTS_REMOVE_FROM_PATH
  ClearErrors
  ReadRegStr $R1 HKCU "Environment" "Path"
  ${IfNot} ${Errors}
    StrLen $R2 $R1
    IntOp $R3 ${NSIS_MAX_STRLEN} - 300
    ${If} $R2 < $R3
      ${WordReplace} "$R1" ";$INSTDIR\bin" "" "+" $R4
      ${WordReplace} "$R4" "$INSTDIR\bin;" "" "+" $R4
      ${If} $R4 == "$INSTDIR\bin"
        StrCpy $R4 ""
      ${EndIf}
      ${If} $R4 != $R1
        WriteRegExpandStr HKCU "Environment" "Path" "$R4"
        !insertmacro NTS_BROADCAST_ENV
      ${EndIf}
    ${EndIf}
  ${EndIf}
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  !insertmacro NTS_REMOVE_FROM_PATH
  Delete "$INSTDIR\bin\ntscli-task.exe"
  Delete "$INSTDIR\bin\wb.exe"
  RMDir "$INSTDIR\bin"
!macroend

Function WbPathPageCreate
  ; Passive (/P) and silent installs skip the question: PATH stays as it was.
  ClearErrors
  ${GetOptions} $CMDLINE "/P" $R0
  ${IfNot} ${Errors}
    Abort
  ${EndIf}
  !insertmacro MUI_HEADER_TEXT "Command-line tool" "Use NexTaskSpace from a terminal with ntscli-task."
  nsDialogs::Create 1018
  Pop $R0
  ${If} $R0 == error
    Abort
  ${EndIf}
  ${NSD_CreateLabel} 0 0 100% 40u "NexTaskSpace includes ntscli-task, a command-line client that follows the same rules as the app: ntscli-task add, ntscli-task list, ntscli-task move, ntscli-task comment and more. AI agents use it through the NexTaskSpace skill (ntscli-task skill init). It can't delete anything.$\r$\n$\r$\nIt is installed in $INSTDIR\bin."
  Pop $R0
  ${NSD_CreateCheckbox} 0 52u 100% 12u "&Add ntscli-task to PATH for this user"
  Pop $WbPathBox
  ; Checked when an earlier install already added it.
  ReadRegStr $R1 HKCU "Environment" "Path"
  ${WordFind} "$R1" "$INSTDIR\bin" "E+1{" $R2
  ${IfNot} ${Errors}
    ${NSD_Check} $WbPathBox
  ${EndIf}
  ${NSD_CreateLabel} 0 70u 100% 24u "Open a new terminal afterwards so it sees the change. Settings › Command line in the app lists the commands."
  Pop $R0
  nsDialogs::Show
FunctionEnd

Function WbPathPageLeave
  ${NSD_GetState} $WbPathBox $R0
  !insertmacro NTS_REMOVE_FROM_PATH
  ${If} $R0 == ${BST_CHECKED}
    ClearErrors
    ReadRegStr $R1 HKCU "Environment" "Path"
    StrLen $R2 $R1
    IntOp $R3 ${NSIS_MAX_STRLEN} - 300
    ${If} $R2 >= $R3
      MessageBox MB_ICONINFORMATION|MB_OK "Your PATH is too long for the installer to change safely. Add $INSTDIR\bin to it by hand to use ntscli-task anywhere."
    ${Else}
      ${If} $R1 == ""
        StrCpy $R1 "$INSTDIR\bin"
      ${Else}
        StrCpy $R1 "$R1;$INSTDIR\bin"
      ${EndIf}
      WriteRegExpandStr HKCU "Environment" "Path" "$R1"
      !insertmacro NTS_BROADCAST_ENV
    ${EndIf}
  ${EndIf}
FunctionEnd
