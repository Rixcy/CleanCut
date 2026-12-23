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
  WriteRegStr SHCTX "Software\Classes\CleanCut.Video\shell\open\command" "" '"$INSTDIR\${MAINBINARYNAME}.exe" "%1"'
  WriteRegStr SHCTX "Software\Classes\.mp4\OpenWithProgids" "CleanCut.Video" ""
  WriteRegStr SHCTX "Software\Classes\.mov\OpenWithProgids" "CleanCut.Video" ""
  WriteRegStr SHCTX "Software\Classes\.mkv\OpenWithProgids" "CleanCut.Video" ""
  WriteRegStr SHCTX "Software\Classes\.webm\OpenWithProgids" "CleanCut.Video" ""
  WriteRegStr SHCTX "Software\Classes\.avi\OpenWithProgids" "CleanCut.Video" ""
  WriteRegStr SHCTX "Software\Classes\.wmv\OpenWithProgids" "CleanCut.Video" ""
  !insertmacro UPDATEFILEASSOC
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  DeleteRegKey SHCTX "Software\Classes\CleanCut.Video"
  DeleteRegValue SHCTX "Software\Classes\.mp4\OpenWithProgids" "CleanCut.Video"
  DeleteRegValue SHCTX "Software\Classes\.mov\OpenWithProgids" "CleanCut.Video"
  DeleteRegValue SHCTX "Software\Classes\.mkv\OpenWithProgids" "CleanCut.Video"
  DeleteRegValue SHCTX "Software\Classes\.webm\OpenWithProgids" "CleanCut.Video"
  DeleteRegValue SHCTX "Software\Classes\.avi\OpenWithProgids" "CleanCut.Video"
  DeleteRegValue SHCTX "Software\Classes\.wmv\OpenWithProgids" "CleanCut.Video"
  !insertmacro UPDATEFILEASSOC
!macroend
