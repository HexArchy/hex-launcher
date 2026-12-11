; Hex Launcher installer hooks (Tauri NSIS bundle, per-user install).
;
; * Finish page offers a desktop shortcut (checked) and "run Hex Launcher" (checked); a start-menu page offers the menu shortcut.
; * User data lives in %USERPROFILE%\.hex-launcher (library, settings, pictures, optional components). It is never touched
;   by install, upgrade or a normal uninstall. The uninstaller's "delete my data" box is unchecked by default; only when the
;   user ticks it (or passes /DELETEAPPDATA) is that one folder removed. Upgrades (/UPDATE) never remove anything.


!macro NSIS_HOOK_POSTUNINSTALL
  ${If} $DeleteAppDataCheckboxState = 1
  ${AndIf} $UpdateMode <> 1
  ${AndIf} $PROFILE != ""
    SetShellVarContext current
    RMDir /r "$PROFILE\.hex-launcher"
  ${EndIf}
!macroend

; Dependencies: always fetch Microsoft's WebView2 bootstrapper and run it, even when a runtime is registered, so a
; runtime that is outdated or damaged gets updated/repaired (seen: 0x80080005 on start). Failures are not fatal here:
; the app itself explains WebView2 problems on start.
!macro NSIS_HOOK_POSTINSTALL
  ${If} $UpdateMode <> 1
    DetailPrint "WebView2: download / проверка..."
    Delete "$TEMP\HexWebView2Setup.exe"
    NSISdl::download "https://go.microsoft.com/fwlink/p/?LinkId=2124703" "$TEMP\HexWebView2Setup.exe"
    Pop $R0
    ${If} $R0 == "success"
      DetailPrint "WebView2: install / установка..."
      ExecWait '"$TEMP\HexWebView2Setup.exe" /silent /install' $R1
      DetailPrint "WebView2: exit code $R1"
      Delete "$TEMP\HexWebView2Setup.exe"
    ${Else}
      DetailPrint "WebView2: download failed ($R0)"
    ${EndIf}
  ${EndIf}
!macroend
