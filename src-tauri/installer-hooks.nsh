; LiteDock's additions to the installer (tauri.conf.json > bundle > windows > nsis > installerHooks).
;
; Windows caches a shortcut's icon by file path, so after an update a shortcut to LiteDock.exe can keep
; showing the previous icon. Every install therefore puts the icon in its own file and points the existing
; shortcuts at it. Change the number in the name whenever the artwork changes.
!define LD_ICON "app-icon-v2.ico"
; read here: inside a macro, __FILEDIR__ would be the generated installer's folder
!define LD_ICON_SOURCE "${__FILEDIR__}\icons\icon.ico"

!macro LD_POINT_SHORTCUT lnk
  !insertmacro IsShortcutTarget "${lnk}" "$INSTDIR\${MAINBINARYNAME}.exe"
  Pop $0
  ${If} $0 = 1
    !insertmacro ComHlpr_CreateInProcInstance ${CLSID_ShellLink} ${IID_IShellLink} r0 ""
    ${If} $0 P<> 0
      ${IUnknown::QueryInterface} $0 '("${IID_IPersistFile}",.r1)'
      ${If} $1 P<> 0
        ; only the icon changes: place, pin and app id stay as they are
        ${IPersistFile::Load} $1 '("${lnk}", ${STGM_READWRITE})'
        ${IShellLink::SetIconLocation} $0 '(w "$INSTDIR\${LD_ICON}", 0)'
        ${IPersistFile::Save} $1 '("${lnk}",1)'
        ${IUnknown::Release} $1 ""
      ${EndIf}
      ${IUnknown::Release} $0 ""
    ${EndIf}
  ${EndIf}
!macroend

!macro NSIS_HOOK_POSTINSTALL
  File "/oname=$INSTDIR\${LD_ICON}" "${LD_ICON_SOURCE}"
  !insertmacro LD_POINT_SHORTCUT "$SMPROGRAMS\${PRODUCTNAME}.lnk"
  !insertmacro LD_POINT_SHORTCUT "$DESKTOP\${PRODUCTNAME}.lnk"
  !insertmacro LD_POINT_SHORTCUT "$APPDATA\Microsoft\Internet Explorer\Quick Launch\User Pinned\TaskBar\${PRODUCTNAME}.lnk"
  ; tell Explorer to draw icons again (SHCNE_ASSOCCHANGED)
  System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)'
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  Delete "$INSTDIR\${LD_ICON}"
  RMDir "$INSTDIR"
!macroend
