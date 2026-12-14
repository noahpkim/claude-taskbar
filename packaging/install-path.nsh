; Existing command hooks use this exact executable location across upgrades.
!define HOOK_DIR "$LOCALAPPDATA\Programs\claude-taskbar"
!define MUI_CUSTOMFUNCTION_GUIINIT SetHookDirectory
!define MUI_DIRECTORYPAGE_TEXT_TOP "The install folder is fixed so existing command hooks keep working."

Function SetHookDirectory
  StrCpy $INSTDIR "${HOOK_DIR}"
FunctionEnd

Function .onVerifyInstDir
  StrCmp $INSTDIR "${HOOK_DIR}" +2
  Abort
FunctionEnd

; Silent installs skip GUI initialization. Tauri already called SetOutPath.
!macro NSIS_HOOK_PREINSTALL
  Call SetHookDirectory
  SetOutPath "$INSTDIR"
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  ; Tauri also runs the uninstaller during updates. Keep the user's integrations then.
  ${If} $UpdateMode <> 1
    Push $R0
    StrCpy $R0 "$OUTDIR"
    SetOutPath "$INSTDIR"
    ExecWait '"$SYSDIR\taskkill.exe" /IM claude-taskbar.exe /F'
    ExecWait '"$INSTDIR\claude-taskbar.exe" --uninstall-statusline'
    ExecWait '"$INSTDIR\claude-taskbar.exe" --uninstall-hooks'
    SetOutPath "$R0"
    Pop $R0
    ClearErrors
  ${EndIf}
!macroend
