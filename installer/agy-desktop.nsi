!define APP_NAME "agy desktop"
!define APP_VERSION "0.3.5"
!define APP_EXE "agy-desktop.exe"
Name "${APP_NAME} ${APP_VERSION}"
OutFile "..\bin\agy-desktop-setup-${APP_VERSION}.exe"
InstallDir "$LOCALAPPDATA\Programs\agy-desktop"
RequestExecutionLevel user
Icon "..\src-tauri\assets\app.ico"
UninstallIcon "..\src-tauri\assets\app.ico"
Page directory
Page instfiles
UninstPage uninstConfirm
UninstPage instfiles

Section "Install"
  SetOutPath "$INSTDIR"
  File "..\bin\agy-desktop.exe"
  File "..\README.md"
  File "..\LICENSE"
  File "..\NOTICE"
  File "..\CHANGELOG.md"
  CreateShortcut "$DESKTOP\agy desktop.lnk" "$INSTDIR\${APP_EXE}" "" "$INSTDIR\${APP_EXE}" 0
  CreateDirectory "$SMPROGRAMS\agy desktop"
  CreateShortcut "$SMPROGRAMS\agy desktop\agy desktop.lnk" "$INSTDIR\${APP_EXE}" "" "$INSTDIR\${APP_EXE}" 0
  WriteUninstaller "$INSTDIR\uninstall.exe"
  CreateShortcut "$SMPROGRAMS\agy desktop\Uninstall.lnk" "$INSTDIR\uninstall.exe"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\agy-desktop" "DisplayName" "${APP_NAME}"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\agy-desktop" "DisplayVersion" "${APP_VERSION}"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\agy-desktop" "DisplayIcon" "$INSTDIR\${APP_EXE}"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\agy-desktop" "UninstallString" "$INSTDIR\uninstall.exe"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\agy-desktop" "InstallLocation" "$INSTDIR"
SectionEnd

Section "Uninstall"
  Delete "$DESKTOP\agy desktop.lnk"
  Delete "$SMPROGRAMS\agy desktop\agy desktop.lnk"
  Delete "$SMPROGRAMS\agy desktop\Uninstall.lnk"
  RMDir "$SMPROGRAMS\agy desktop"
  Delete "$INSTDIR\agy-desktop.exe"
  Delete "$INSTDIR\README.md"
  Delete "$INSTDIR\LICENSE"
  Delete "$INSTDIR\NOTICE"
  Delete "$INSTDIR\CHANGELOG.md"
  Delete "$INSTDIR\uninstall.exe"
  RMDir "$INSTDIR"
  DeleteRegKey HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\agy-desktop"
SectionEnd
