; "Open with Fairfold Quoin" on a folder's context menu in File Explorer (#89), for
; the NSIS installer. The MSI writes the same keys from folder-menu.wxs.
; SHCTX is the current user's classes in a per-user install. These are
; extra verbs: Explorer keeps its own "open", so folders still open there.

!macro NSIS_HOOK_POSTINSTALL
  WriteRegStr SHCTX "Software\Classes\Directory\shell\Quoin" "" "Open with Fairfold Quoin"
  WriteRegStr SHCTX "Software\Classes\Directory\shell\Quoin" "Icon" "$\"$INSTDIR\${MAINBINARYNAME}.exe$\",0"
  WriteRegStr SHCTX "Software\Classes\Directory\shell\Quoin\command" "" "$\"$INSTDIR\${MAINBINARYNAME}.exe$\" $\"%1$\""
  WriteRegStr SHCTX "Software\Classes\Directory\Background\shell\Quoin" "" "Open with Fairfold Quoin"
  WriteRegStr SHCTX "Software\Classes\Directory\Background\shell\Quoin" "Icon" "$\"$INSTDIR\${MAINBINARYNAME}.exe$\",0"
  WriteRegStr SHCTX "Software\Classes\Directory\Background\shell\Quoin\command" "" "$\"$INSTDIR\${MAINBINARYNAME}.exe$\" $\"%V$\""
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  DeleteRegKey SHCTX "Software\Classes\Directory\shell\Quoin"
  DeleteRegKey SHCTX "Software\Classes\Directory\Background\shell\Quoin"
!macroend
