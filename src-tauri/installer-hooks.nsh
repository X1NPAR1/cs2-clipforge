; Finish-flow page: lets the user tick "install the required tools" (HLAE + FFmpeg). The app
; downloads them from their official GitHub releases on first start when the box was ticked.
!include nsDialogs.nsh

Var ToolsCheckbox
Var ToolsWanted

LangString toolsTitle ${LANG_ENGLISH} "Required tools"
LangString toolsTitle ${LANG_TURKISH} "Gerekli araçlar"
LangString toolsText ${LANG_ENGLISH} "ClipForge records with HLAE and encodes with FFmpeg. They are downloaded from their official GitHub releases (about 200 MB) the first time ClipForge starts."
LangString toolsText ${LANG_TURKISH} "ClipForge kayıt için HLAE, video için FFmpeg kullanır. Bunlar ClipForge ilk açıldığında resmi GitHub sürümlerinden indirilir (yaklaşık 200 MB)."
LangString toolsBox ${LANG_ENGLISH} "Install the required tools (HLAE, FFmpeg)"
LangString toolsBox ${LANG_TURKISH} "Gerekli araçları da kur (HLAE, FFmpeg)"

Function ToolsPage
  ${If} $PassiveMode = 1
  ${OrIf} $UpdateMode = 1
    Abort
  ${EndIf}
  !insertmacro MUI_HEADER_TEXT "$(toolsTitle)" ""
  nsDialogs::Create 1018
  Pop $0
  ${NSD_CreateLabel} 0 0 100% 40u "$(toolsText)"
  Pop $0
  ${NSD_CreateCheckbox} 0 48u 100% 12u "$(toolsBox)"
  Pop $ToolsCheckbox
  ${NSD_Check} $ToolsCheckbox
  nsDialogs::Show
FunctionEnd

Function ToolsLeave
  ${NSD_GetState} $ToolsCheckbox $ToolsWanted
  ${If} $ToolsWanted == ${BST_CHECKED}
    CreateDirectory "$LOCALAPPDATA\com.x1npar1.clipforge"
    FileOpen $0 "$LOCALAPPDATA\com.x1npar1.clipforge\install-tools.flag" w
    FileClose $0
  ${EndIf}
FunctionEnd

!macro NSIS_HOOK_PREFINISHPAGE
  Page custom ToolsPage ToolsLeave
!macroend
