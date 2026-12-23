; The two FFmpeg tools share most of their code. A dictionary that spans both halves the installer.
SetCompressorDictSize 128

!macro NSIS_HOOK_PREFINISHPAGE
  ; Goes straight on to the last page once the files are in place.
  !undef MUI_FINISHPAGE_NOAUTOCLOSE

  ; "Run CleanCut" opens the shortcut, because Windows does not know the icon of the app itself yet
  ; and would show a blank one in the taskbar.
  !undef MUI_FINISHPAGE_RUN_FUNCTION
  !define MUI_FINISHPAGE_RUN_FUNCTION OpenShortcut
  Function OpenShortcut
    Exec '"$WINDIR\explorer.exe" "$SMPROGRAMS\${PRODUCTNAME}.lnk"'
  FunctionEnd
!macroend

; Offers CleanCut under "Open with" for videos, without making it the default player.
!macro NSIS_HOOK_POSTINSTALL
  !define APPLICATION "Software\Classes\Applications\${MAINBINARYNAME}.exe"
  WriteRegStr SHCTX "${APPLICATION}\shell\open\command" "" '"$INSTDIR\${MAINBINARYNAME}.exe" "%1"'
  WriteRegStr SHCTX "${APPLICATION}\SupportedTypes" ".mp4" ""
  WriteRegStr SHCTX "${APPLICATION}\SupportedTypes" ".mov" ""
  WriteRegStr SHCTX "${APPLICATION}\SupportedTypes" ".mkv" ""
  WriteRegStr SHCTX "${APPLICATION}\SupportedTypes" ".webm" ""
  WriteRegStr SHCTX "${APPLICATION}\SupportedTypes" ".avi" ""
  WriteRegStr SHCTX "${APPLICATION}\SupportedTypes" ".wmv" ""
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  DeleteRegKey SHCTX "Software\Classes\Applications\${MAINBINARYNAME}.exe"
!macroend
