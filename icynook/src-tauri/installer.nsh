; Tauri closes the application by killing all its processes, guard included: nothing would give
; the taskbar back. So ask Icynook to quit properly first.

!macro NSIS_HOOK_PREINSTALL
  ${If} ${FileExists} "$INSTDIR\${MAINBINARYNAME}.exe"
    ExecWait '"$INSTDIR\${MAINBINARYNAME}.exe" --quit'
  ${EndIf}
!macroend

!macro NSIS_HOOK_POSTINSTALL
  ; Takes over the settings of "Mode Mac", the name of 0.1, and uninstalls it.
  ExecWait '"$INSTDIR\${MAINBINARYNAME}.exe" --adopt'
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  ${If} $UpdateMode = 1
    ExecWait '"$INSTDIR\${MAINBINARYNAME}.exe" --quit'
  ${Else}
    ; Also removes the start with Windows.
    ExecWait '"$INSTDIR\${MAINBINARYNAME}.exe" --uninstall'
  ${EndIf}
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  ; The settings only go if the "delete data" box is ticked.
  ${If} $DeleteAppDataCheckboxState = 1
  ${AndIf} $UpdateMode <> 1
    RMDir /r "$APPDATA\Icynook"
  ${EndIf}
!macroend
