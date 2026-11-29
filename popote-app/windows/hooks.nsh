; Hooks NSIS de l'installateur Popote (bundle.windows.nsis.installerHooks).
;
; Première installation: copie les données de départ (bundle-data/ à la
; racine du dépôt: base SQLite, photos, profil actif) dans %APPDATA%\Popote,
; seulement si ce dossier n'existe pas encore. Une mise à jour ou une
; réinstallation ne touche jamais aux données existantes.
;
; Les fichiers sont embarqués dans l'installateur à la compilation (File /r)
; et extraits directement vers %APPDATA%\Popote: pas de copie en double dans
; le dossier d'installation. Sans bundle-data/popote.db (clone neuf), le build
; réussit avec un avertissement et l'installateur ne fournit aucune donnée.

; Chemin figé ici, à l'inclusion: dans une macro, ${__FILEDIR__} serait
; évalué à l'insertion, donc relatif au installer.nsi généré dans target/.
!define POPOTE_BUNDLE_DATA "${__FILEDIR__}\..\..\bundle-data"

!macro NSIS_HOOK_POSTINSTALL
  !if /FileExists "${POPOTE_BUNDLE_DATA}\popote.db"
    SetShellVarContext current
    IfFileExists "$APPDATA\Popote\*.*" popote_donnees_existantes
      DetailPrint "Copie des données de départ dans $APPDATA\Popote"
      SetOutPath "$APPDATA\Popote"
      File /r "${POPOTE_BUNDLE_DATA}\*.*"
      SetOutPath "$INSTDIR"
    popote_donnees_existantes:
  !else
    !warning "bundle-data/popote.db absent: installateur sans données de départ"
  !endif
!macroend
