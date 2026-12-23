; Hex Launcher installer hooks (Tauri NSIS bundle, per-machine install: the installer and every update ask for administrator rights).
;
; * Finish page offers a desktop shortcut (checked) and "run Hex Launcher" (checked); a start-menu page offers the menu shortcut.
; * User data lives in %USERPROFILE%\.hex-launcher (library, settings, pictures, optional components). It is never touched
;   by install, upgrade or a normal uninstall. The uninstaller's "delete my data" box is unchecked by default; only when the
;   user ticks it (or passes /DELETEAPPDATA) is that one folder removed. Upgrades (/UPDATE) never remove anything.
; * crates/hex-setup shows this installer to the user. It has two private switches, nobody else should use them:
;     /HEXUI=<token>    what is being done is written to HKLM\${MANUPRODUCTKEY} "SetupStage" as "<token> <word>". Only administrators
;                       can write there and everybody can read, so the picture (which has no rights) cannot be used to change anything.
;     /HEXNODESKTOP     no new desktop shortcut (a silent install always makes one); one that was there stays.
; * An update (/P /UPDATE, what every released version passes) shows hex-setup-view.exe instead of the installer's own window. That is
;   only a picture: nothing here waits for it, and without it, or when something fails, this window is there as before.

Var HexToken
Var HexKeepDesktop
Var HexView

; calm words of our own on the pages (English.nsh, Russian.nsh)
!define MUI_WELCOMEPAGE_TITLE "$(hexWelcomeTitle)"
!define MUI_WELCOMEPAGE_TEXT "$(hexWelcomeText)"
!define MUI_UNCONFIRMPAGE_TEXT_TOP "$(hexUninstallText)"
!define MUI_CUSTOMFUNCTION_GUIINIT HexGuiInit

!macro HexStage WORD
  ${If} $HexToken != ""
    WriteRegStr HKLM "${MANUPRODUCTKEY}" "SetupStage" "$HexToken ${WORD}"
  ${EndIf}
!macroend

; The template expands this where functions may stand and all its variables exist: the rest of the picture lives here.
!macro NSIS_HOOK_PREFINISHPAGE
  !define MUI_FINISHPAGE_TITLE "$(hexFinishTitle)"
  !define MUI_FINISHPAGE_TEXT "$(hexFinishText)"
  !define MUI_FINISHPAGE_RUN_TEXT "$(hexRun)"

  Function HexGuiInit
    !if /FileExists "${TAURIDIR}\..\..\target\installer\hex-setup-view.exe"
      ${If} $PassiveMode = 1
      ${AndIf} $UpdateMode = 1
        System::Call "kernel32::GetTickCount() i .R0"
        StrCpy $HexToken "u$R0"
        InitPluginsDir
        File "/oname=$PLUGINSDIR\hex-setup-view.exe" "${TAURIDIR}\..\..\target\installer\hex-setup-view.exe"
        StrCpy $R1 ""
        ${GetOptions} $InstallerArgs "/HEXRECT=" $R2
        ${IfNot} ${Errors}
          StrCpy $R1 "$R1 --at $R2"
        ${EndIf}
        ${GetOptions} $InstallerArgs "/R" $R2
        ${IfNot} ${Errors}
          StrCpy $R1 "$R1 --restart"
        ${EndIf}
        ClearErrors
        Exec '"$PLUGINSDIR\hex-setup-view.exe" --update-view --dir "$INSTDIR" --kb ${ESTIMATEDSIZE} --version ${VERSION} --token $HexToken$R1'
        ${IfNot} ${Errors}
          StrCpy $HexView 1
          ; our own window stays, unseen and off the taskbar
          System::Call "user32::GetWindowLong(p $HWNDPARENT, i -20) i .R0"
          IntOp $R0 $R0 | 0x00080080
          IntOp $R0 $R0 & 0xFFFBFFFF
          System::Call "user32::SetWindowLong(p $HWNDPARENT, i -20, i R0)"
          System::Call "user32::SetLayeredWindowAttributes(p $HWNDPARENT, i 0, i 0, i 2)"
        ${EndIf}
        ClearErrors
      ${EndIf}
    !endif
  FunctionEnd

  Function HexShowSelf
    ${If} $HexView = 1
      StrCpy $HexView 2
      System::Call "user32::GetWindowLong(p $HWNDPARENT, i -20) i .R0"
      IntOp $R0 $R0 & 0xFFFFFF7F
      IntOp $R0 $R0 | 0x00040000
      ShowWindow $HWNDPARENT ${SW_HIDE}
      System::Call "user32::SetWindowLong(p $HWNDPARENT, i -20, i R0)"
      System::Call "user32::SetLayeredWindowAttributes(p $HWNDPARENT, i 0, i 255, i 2)"
      ShowWindow $HWNDPARENT ${SW_SHOW}
    ${EndIf}
  FunctionEnd

  ; the reason is in this window: the picture goes, the window comes
  Function .onInstFailed
    !insertmacro HexStage "failed"
    Call HexShowSelf
  FunctionEnd

  ; Hex is started before this. The picture leaves when Hex is on the screen; its file can only be removed after that.
  Function .onGUIEnd
    ${If} $HexView <> ""
      StrCpy $R0 0
      ${Do}
        FindWindow $R1 "HexLauncherUpdateView"
        ${If} $R1 = 0
        ${OrIf} $R0 > 80
          ${Break}
        ${EndIf}
        Sleep 100
        IntOp $R0 $R0 + 1
      ${Loop}
      Sleep 200
      DeleteRegValue HKLM "${MANUPRODUCTKEY}" "SetupStage"
    ${EndIf}
  FunctionEnd
!macroend

!macro NSIS_HOOK_PREINSTALL
  ${GetOptions} $InstallerArgs "/HEXUI=" $R0
  ${IfNot} ${Errors}
    StrCpy $HexToken $R0
  ${EndIf}
  ClearErrors
  StrCpy $HexKeepDesktop 1
  ${GetOptions} $InstallerArgs "/HEXNODESKTOP" $R0
  ${IfNot} ${Errors}
  ${AndIfNot} ${FileExists} "$DESKTOP\${PRODUCTNAME}.lnk"
    StrCpy $HexKeepDesktop 0
  ${EndIf}
  ClearErrors
  !insertmacro HexStage "files"
!macroend


!macro NSIS_HOOK_POSTUNINSTALL
  ${If} $DeleteAppDataCheckboxState = 1
  ${AndIf} $UpdateMode <> 1
  ${AndIf} $PROFILE != ""
    SetShellVarContext current
    RMDir /r "$PROFILE\.hex-launcher"
  ${EndIf}
  SetShellVarContext all
  DeleteRegValue HKLM "${MANUPRODUCTKEY}" "SetupStage"
!macroend

; Dependencies: always fetch Microsoft's WebView2 bootstrapper and run it, even when a runtime is registered, so a
; runtime that is outdated or damaged gets updated/repaired (seen: 0x80080005 on start). Failures are not fatal here:
; the app itself explains WebView2 problems on start.
!macro NSIS_HOOK_POSTINSTALL
  !insertmacro HexStage "finish"
  ${If} $HexView = 1
    FindWindow $R0 "HexLauncherUpdateView"
    ${If} $R0 = 0
      Call HexShowSelf
    ${EndIf}
  ${EndIf}
  ${If} $HexKeepDesktop = 0
    Delete "$DESKTOP\${PRODUCTNAME}.lnk"
  ${EndIf}
  !insertmacro HexMovePerUserInstall
  StrCpy $R8 "done"
  ${If} $UpdateMode <> 1
    !insertmacro HexStage "webview"
    DetailPrint "WebView2: download / проверка..."
    Delete "$TEMP\HexWebView2Setup.exe"
    NSISdl::download "https://go.microsoft.com/fwlink/p/?LinkId=2124703" "$TEMP\HexWebView2Setup.exe"
    Pop $R0
    ${If} $R0 == "success"
      DetailPrint "WebView2: install / установка..."
      ExecWait '"$TEMP\HexWebView2Setup.exe" /silent /install' $R1
      DetailPrint "WebView2: exit code $R1"
      ${If} $R1 <> 0
        StrCpy $R8 "done-webview-failed"
      ${EndIf}
      Delete "$TEMP\HexWebView2Setup.exe"
    ${Else}
      DetailPrint "WebView2: download failed ($R0)"
      StrCpy $R8 "done-webview-failed"
    ${EndIf}
  ${EndIf}
  !insertmacro HexStage "$R8"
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
