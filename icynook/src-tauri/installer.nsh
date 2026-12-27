; Tauri ferme l'application en tuant tous ses processus, gardien compris : rien ne rendrait plus
; la barre des tâches. On demande donc à Icynook de quitter proprement avant.

!macro NSIS_HOOK_PREINSTALL
  ${If} ${FileExists} "$INSTDIR\${MAINBINARYNAME}.exe"
    ExecWait '"$INSTDIR\${MAINBINARYNAME}.exe" --quit'
  ${EndIf}
!macroend

!macro NSIS_HOOK_POSTINSTALL
  ; Reprend les réglages de « Mode Mac », le nom de la 0.1, et la désinstalle.
  ExecWait '"$INSTDIR\${MAINBINARYNAME}.exe" --adopt'
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  ${If} $UpdateMode = 1
    ExecWait '"$INSTDIR\${MAINBINARYNAME}.exe" --quit'
  ${Else}
    ; Retire aussi le lancement au démarrage.
    ExecWait '"$INSTDIR\${MAINBINARYNAME}.exe" --uninstall'
  ${EndIf}
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  ; Les réglages ne partent que si la case « supprimer les données » est cochée.
  ${If} $DeleteAppDataCheckboxState = 1
  ${AndIf} $UpdateMode <> 1
    RMDir /r "$APPDATA\Icynook"
  ${EndIf}
!macroend
