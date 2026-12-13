; Hex Launcher installer hooks (Tauri NSIS bundle, per-machine install: the installer and every update ask for administrator rights).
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
  !insertmacro HexMovePerUserInstall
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

; Versions up to 0.4.5 were installed per user, without administrator rights, in %LOCALAPPDATA%\Hex Launcher. Once the program
; is in its new folder, that old copy goes away so there is exactly one Hex Launcher: its files, its "Apps & features" entry and
; its shortcuts. Shortcuts the user had are kept and pointed at the new program when updating (an update makes no shortcuts of
; its own); on a normal install they are removed, because the installer has just made the all-users ones. The user data
; (%USERPROFILE%\.hex-launcher) is not touched. The autostart entry is repaired by the program itself on its next start.
!macro HexMovePerUserInstall
  SetShellVarContext current
  StrCpy $R7 "$LOCALAPPDATA\${PRODUCTNAME}"
  ${If} $R7 != $INSTDIR
  ${AndIf} ${FileExists} "$R7\${MAINBINARYNAME}.exe"
    DetailPrint "Old per-user copy found ($R7): removing it"
    !insertmacro HexMoveShortcut "$DESKTOP\${PRODUCTNAME}.lnk"
    !insertmacro HexMoveShortcut "$SMPROGRAMS\${PRODUCTNAME}\${PRODUCTNAME}.lnk"
    !insertmacro HexMoveShortcut "$SMPROGRAMS\${PRODUCTNAME}.lnk"
    RMDir "$SMPROGRAMS\${PRODUCTNAME}"
    ; the old program has just quit (the updater ends it before this installer runs): anything still locked goes at the next restart
    RMDir /r /REBOOTOK "$R7"
    DeleteRegKey HKCU "${UNINSTKEY}"
    DeleteRegValue HKCU "${MANUPRODUCTKEY}" ""
  ${EndIf}
  SetShellVarContext all
!macroend

!macro HexMoveShortcut LNK
  ${If} ${FileExists} "${LNK}"
    ${If} $UpdateMode = 1
      CreateShortcut "${LNK}" "$INSTDIR\${MAINBINARYNAME}.exe"
      !insertmacro SetLnkAppUserModelId "${LNK}"
    ${Else}
      Delete "${LNK}"
    ${EndIf}
  ${EndIf}
!macroend
