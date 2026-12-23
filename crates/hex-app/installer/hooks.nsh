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

; * An update keeps the old program beside the new one until everything is written. When something fails (a full disk, a file nobody lets
;   go of), the old one is put back and started, so the user always has a Hex that works, and it comes back exactly once: after success
;   Tauri's template starts it, after a failure .onInstFailed. The renamed old program may go on running for another user of this
;   computer who is signed in too; it leaves with the next update or restart.

Var HexToken
Var HexKeepDesktop
Var HexView
Var HexOld          ; where the old program waits, empty when nothing was moved
Var HexOldVersion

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
          StrCpy $R1 '$R1 --at "$R2"'
        ${EndIf}
        ${GetOptions} $InstallerArgs "/R" $R2
        ${IfNot} ${Errors}
          StrCpy $R1 "$R1 --restart"
        ${EndIf}
        ClearErrors
        Exec '"$PLUGINSDIR\hex-setup-view.exe" --update-view --dir "$INSTDIR" --kb ${ESTIMATEDSIZE} --version ${VERSION} --token $HexToken --parent $HWNDPARENT$R1'
        ${IfNot} ${Errors}
          StrCpy $HexView 1
          ; our own window stays, unseen and off the taskbar
          System::Call "user32::GetWindowLong(p $HWNDPARENT, i -20) i .R0"
          IntOp $R0 $R0 | 0x00080080
          IntOp $R0 $R0 & 0xFFFBFFFF
          System::Call "user32::SetWindowLong(p $HWNDPARENT, i -20, i R0)"
          System::Call "user32::SetLayeredWindowAttributes(p $HWNDPARENT, i 0, i 0, i 2)"
          ; the same program again, without a window and under another name: when the picture is ended by force and this installer then
          ; has to stop, it presses the button nobody can see
          File "/oname=$PLUGINSDIR\hex-setup-keep.exe" "${TAURIDIR}\..\..\target\installer\hex-setup-view.exe"
          Exec '"$PLUGINSDIR\hex-setup-keep.exe" --update-keep --token $HexToken --parent $HWNDPARENT'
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

  ; NSIS calls this when its button is pressed after it had to stop. During an update hex-setup-view.exe presses it, because nobody can see
  ; the window; the reason was said in a message before, and Hex tells the user that the old version is still there.
  Function .onInstFailed
    ${If} $HexOld != ""
      Delete "$INSTDIR\${MAINBINARYNAME}.exe"
      Rename "$HexOld" "$INSTDIR\${MAINBINARYNAME}.exe"
      WriteRegStr SHCTX "${UNINSTKEY}" "DisplayVersion" "$HexOldVersion"
      StrCpy $HexOld ""
    ${EndIf}
    !insertmacro HexStage "failed"
    ${If} $PassiveMode = 1
    ${AndIf} $UpdateMode = 1
    ${AndIf} ${FileExists} "$INSTDIR\${MAINBINARYNAME}.exe"
      ClearErrors
      ${GetOptions} $InstallerArgs "/R" $R0
      ${IfNot} ${Errors}
        ${GetOptions} $InstallerArgs "/ARGS" $R0
        nsis_tauri_utils::RunAsUser "$INSTDIR\${MAINBINARYNAME}.exe" "$R0"
      ${EndIf}
    ${EndIf}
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
      Sleep 400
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
  ${If} $UpdateMode = 1
  ${AndIf} ${FileExists} "$INSTDIR\${MAINBINARYNAME}.exe"
    ; it was started a moment ago: give its window time to stand, then nothing is written before it can be seen
    ${If} $HexView = 1
      StrCpy $R1 0
      ${Do}
        FindWindow $R0 "HexLauncherUpdateView"
        ${If} $R0 <> 0
        ${OrIf} $R1 > 40
          ${Break}
        ${EndIf}
        Sleep 100
        IntOp $R1 $R1 + 1
      ${Loop}
    ${EndIf}
    !insertmacro HexNeedsView
    ; both programs have to fit for a moment
    ${GetRoot} "$INSTDIR" $R0
    ClearErrors
    ${DriveSpace} "$R0\" "/D=F /S=M" $R1
    ${IfNot} ${Errors}
      IntOp $R2 ${ESTIMATEDSIZE} / 1024
      IntOp $R2 $R2 + 8
      ${If} $R1 < $R2
        MessageBox MB_OK|MB_ICONEXCLAMATION "$(hexNoRoom)" /SD IDOK
        Abort "$(hexNoRoom)"
      ${EndIf}
    ${EndIf}
    System::Call "kernel32::GetTickCount() i .R0"
    IntFmt $R0 "%08X" $R0
    ReadRegStr $HexOldVersion SHCTX "${UNINSTKEY}" "DisplayVersion"
    ClearErrors
    Rename "$INSTDIR\${MAINBINARYNAME}.exe" "$INSTDIR\${MAINBINARYNAME}.$R0.old"
    ${IfNot} ${Errors}
      StrCpy $HexOld "$INSTDIR\${MAINBINARYNAME}.$R0.old"
      ; the Hex that asked for this update is closing. One that hangs would swallow the start of the new one, so it is ended after 5 s;
      ; only the one of this user, the template's own check (every user's) finds nothing to end any more
      StrCpy $R1 0
      ${Do}
        nsis_tauri_utils::FindProcessCurrentUser "${MAINBINARYNAME}.exe"
        Pop $R0
        ${If} $R0 <> 0
          ${Break}
        ${EndIf}
        ${If} $R1 > 20
          nsis_tauri_utils::KillProcessCurrentUser "${MAINBINARYNAME}.exe"
          Pop $R0
          Sleep 500
          ${Break}
        ${EndIf}
        Sleep 250
        IntOp $R1 $R1 + 1
      ${Loop}
    ${EndIf}
    ClearErrors
  ${EndIf}
!macroend

; the picture is gone (closed by force, or it hung and ended itself): this window has to be seen after all
!macro HexNeedsView
  ${If} $HexView = 1
    FindWindow $R0 "HexLauncherUpdateView"
    ${If} $R0 = 0
      Call HexShowSelf
    ${EndIf}
  ${EndIf}
!macroend

; Not NSIS's own `RMDir`: with administrator rights that goes through a junction and empties whatever is behind it. cmd removes the
; junction itself (/d: without what the user has cmd run at every start).
!macro HexRemoveFolder DIR
  System::Call 'kernel32::SetEnvironmentVariable(t "HEX_FOLDER", t "${DIR}")'
  nsExec::Exec '"$SYSDIR\cmd.exe" /d /c rmdir /s /q "%HEX_FOLDER%"'
  Pop $R0
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  ; the template empties these two later, in NSIS's way: nothing is left for it then
  ${If} $DeleteAppDataCheckboxState = 1
  ${AndIf} $UpdateMode <> 1
    SetShellVarContext current
    !insertmacro HexRemoveFolder "$APPDATA\${BUNDLEID}"
    !insertmacro HexRemoveFolder "$LOCALAPPDATA\${BUNDLEID}"
    SetShellVarContext all
  ${EndIf}
  Delete /REBOOTOK "$INSTDIR\${MAINBINARYNAME}.*.old"
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  ${If} $DeleteAppDataCheckboxState = 1
  ${AndIf} $UpdateMode <> 1
  ${AndIf} $PROFILE != ""
    SetShellVarContext current
    !insertmacro HexRemoveFolder "$PROFILE\.hex-launcher"
  ${EndIf}
  SetShellVarContext all
  DeleteRegValue HKLM "${MANUPRODUCTKEY}" "SetupStage"
!macroend

; Dependencies: always fetch Microsoft's WebView2 bootstrapper and run it, even when a runtime is registered, so a
; runtime that is outdated or damaged gets updated/repaired (seen: 0x80080005 on start). Failures are not fatal here:
; the app itself explains WebView2 problems on start.
; This is the only place that does it ("webviewInstallMode": "skip"): Tauri's section and NSIS's download plugin fetch over plain HTTP into
; the user's TEMP and run the file with administrator rights. Here it comes over HTTPS into $PLUGINSDIR, where only administrators can
; write, and runs only when Microsoft signed it (the same rule as signature_ok in src/webview_rt.rs).
!macro NSIS_HOOK_POSTINSTALL
  !insertmacro HexNeedsView
  ; "ignore" in the message about a file that cannot be written comes here without a program
  ${If} $HexOld != ""
  ${AndIfNot} ${FileExists} "$INSTDIR\${MAINBINARYNAME}.exe"
    Abort
  ${EndIf}
  !insertmacro HexStage "finish"
  StrCpy $HexOld ""
  Delete /REBOOTOK "$INSTDIR\${MAINBINARYNAME}.*.old"
  ${If} $HexKeepDesktop = 0
    Delete "$DESKTOP\${PRODUCTNAME}.lnk"
  ${EndIf}
  !insertmacro HexMovePerUserInstall
  StrCpy $R8 "done"
  ${If} $UpdateMode <> 1
    !insertmacro HexStage "webview"
    DetailPrint "WebView2: download / проверка..."
    InitPluginsDir
    ; by environment, so no character of a user's name can end the text; and only Windows' own modules
    System::Call 'kernel32::SetEnvironmentVariable(t "HEX_WEBVIEW", t "$PLUGINSDIR\HexWebView2Setup.exe")'
    System::Call 'kernel32::SetEnvironmentVariable(t "PSModulePath", t "$SYSDIR\WindowsPowerShell\v1.0\Modules")'
    nsExec::Exec /TIMEOUT=300000 `"$SYSDIR\WindowsPowerShell\v1.0\powershell.exe" -NoProfile -NonInteractive -Command "$$ErrorActionPreference = 'Stop'; [Net.ServicePointManager]::SecurityProtocol = 3072; $$f = $$env:HEX_WEBVIEW; (New-Object Net.WebClient).DownloadFile('https://go.microsoft.com/fwlink/p/?LinkId=2124703', $$f); $$s = Get-AuthenticodeSignature -LiteralPath $$f; if ($$s.Status -eq 'Valid' -and $$s.SignerCertificate.Subject -ceq 'CN=Microsoft Corporation, O=Microsoft Corporation, L=Redmond, S=Washington, C=US') { exit 0 }; exit 9"`
    Pop $R0
    ${If} $R0 == "0"
      DetailPrint "WebView2: install / установка..."
      ExecWait '"$PLUGINSDIR\HexWebView2Setup.exe" /silent /install' $R1
      DetailPrint "WebView2: exit code $R1"
      ${If} $R1 <> 0
        StrCpy $R8 "done-webview-failed"
      ${EndIf}
      Delete "$PLUGINSDIR\HexWebView2Setup.exe"
    ${Else}
      DetailPrint "WebView2: download failed or not signed by Microsoft ($R0)"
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
  System::Call "kernel32::GetFileAttributes(t R7) i .R0"
  IntOp $R0 $R0 & 0x400
  ${If} $R7 != $INSTDIR
  ${AndIf} $R0 = 0 ; not a link, which could lead to the program just installed
  ${AndIf} ${FileExists} "$R7\${MAINBINARYNAME}.exe"
    DetailPrint "Old per-user copy found ($R7): removing it"
    !insertmacro HexMoveShortcut "$DESKTOP\${PRODUCTNAME}.lnk"
    !insertmacro HexMoveShortcut "$SMPROGRAMS\${PRODUCTNAME}\${PRODUCTNAME}.lnk"
    !insertmacro HexMoveShortcut "$SMPROGRAMS\${PRODUCTNAME}.lnk"
    RMDir "$SMPROGRAMS\${PRODUCTNAME}"
    ; the old program has just quit (the updater ends it before this installer runs): anything still locked goes at the next restart
    ; by name, because this folder belongs to the user: behind a link there could be any other folder
    Delete /REBOOTOK "$R7\${MAINBINARYNAME}.exe"
    Delete /REBOOTOK "$R7\uninstall.exe"
    Delete /REBOOTOK "$R7\THIRD-PARTY-NOTICES.txt"
    Delete /REBOOTOK "$R7\tools\export-playnite.ps1"
    ${If} ${RebootFlag}
      RMDir /REBOOTOK "$R7\tools"
      RMDir /REBOOTOK "$R7"
    ${Else}
      RMDir "$R7\tools"
      RMDir "$R7"
    ${EndIf}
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
