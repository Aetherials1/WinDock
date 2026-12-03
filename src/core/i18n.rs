/// Live 8-language UI localization (`auto`, `en`, `es`, `fr`, `de`, `ja`, `ko`, `zh`)
/// Matches WinDock's Settings -> General -> Language dropdown ("Changes apply straight away.")

pub fn resolve_lang(code: &str) -> &'static str {
    match code {
        "es" => "es",
        "fr" => "fr",
        "de" => "de",
        "ja" => "ja",
        "ko" => "ko",
        "zh" => "zh",
        "en" => "en",
        _ => {
            // Detect Windows user locale for `"auto"` ("Same as Windows")
            let sys = detect_windows_lang();
            match sys.as_str() {
                "es" => "es",
                "fr" => "fr",
                "de" => "de",
                "ja" => "ja",
                "ko" => "ko",
                "zh" => "zh",
                _ => "en",
            }
        }
    }
}

fn detect_windows_lang() -> String {
    unsafe {
        let mut hkey = windows::Win32::System::Registry::HKEY::default();
        let sub = windows::core::HSTRING::from(r"Control Panel\International");
        if windows::Win32::System::Registry::RegOpenKeyExW(
            windows::Win32::System::Registry::HKEY_CURRENT_USER,
            &sub,
            0,
            windows::Win32::System::Registry::KEY_READ,
            &mut hkey,
        )
        .is_ok()
        {
            let name = windows::core::HSTRING::from("LocaleName");
            let mut buf = [0u16; 32];
            let mut sz = (buf.len() * 2) as u32;
            let ok = windows::Win32::System::Registry::RegQueryValueExW(
                hkey,
                &name,
                None,
                None,
                Some(buf.as_mut_ptr() as *mut u8),
                Some(&mut sz),
            )
            .is_ok();
            let _ = windows::Win32::System::Registry::RegCloseKey(hkey);
            if ok && sz >= 4 {
                let len = (sz as usize / 2).saturating_sub(1);
                let s = String::from_utf16_lossy(&buf[..len]).to_ascii_lowercase();
                return s.split('-').next().unwrap_or("en").to_string();
            }
        }
    }
    "en".into()
}

pub fn tr<'a>(lang: &str, key: &'a str) -> &'a str {
    let l = resolve_lang(lang);
    if l == "en" {
        return key;
    }
    match (l, key) {
        // Settings sidebar & top chrome
        ("es", "SETTINGS") => "AJUSTES",
        ("fr", "SETTINGS") => "PARAMÈTRES",
        ("de", "SETTINGS") => "EINSTELLUNGEN",
        ("ja", "SETTINGS") => "設定",
        ("ko", "SETTINGS") => "설정",
        ("zh", "SETTINGS") => "设置",

        ("es", "Search settings") => "Buscar ajustes",
        ("fr", "Search settings") => "Rechercher…",
        ("de", "Search settings") => "Einstellungen suchen",
        ("ja", "Search settings") => "設定を検索",
        ("ko", "Search settings") => "설정 검색",
        ("zh", "Search settings") => "搜索设置",

        ("es", "General") => "General",
        ("fr", "General") => "Général",
        ("de", "General") => "Allgemein",
        ("ja", "General") => "一般",
        ("ko", "General") => "일반",
        ("zh", "General") => "常规",

        ("es", "Accessibility") => "Accesibilidad",
        ("fr", "Accessibility") => "Accessibilité",
        ("de", "Accessibility") => "Barrierefreiheit",
        ("ja", "Accessibility") => "アクセシビリティ",
        ("ko", "Accessibility") => "접근성",
        ("zh", "Accessibility") => "辅助功能",

        ("es", "Appearance") => "Apariencia",
        ("fr", "Appearance") => "Apparence",
        ("de", "Appearance") => "Darstellung",
        ("ja", "Appearance") => "外観",
        ("ko", "Appearance") => "모양",
        ("zh", "Appearance") => "外观",

        ("es", "Island") => "Isla",
        ("fr", "Island") => "Île",
        ("de", "Island") => "Insel",
        ("ja", "Island") => "アイランド",
        ("ko", "Island") => "아일랜드",
        ("zh", "Island") => "灵动岛",

        ("es", "Taskbar") => "Barra de tareas",
        ("fr", "Taskbar") => "Barre des tâches",
        ("de", "Taskbar") => "Taskleiste",
        ("ja", "Taskbar") => "タスクバー",
        ("ko", "Taskbar") => "작업 표시줄",
        ("zh", "Taskbar") => "任务栏",

        ("es", "Panels") => "Paneles",
        ("fr", "Panels") => "Panneaux",
        ("de", "Panels") => "Panels",
        ("ja", "Panels") => "パネル",
        ("ko", "Panels") => "패널",
        ("zh", "Panels") => "面板",

        ("es", "Widgets") => "Widgets",
        ("fr", "Widgets") => "Widgets",
        ("de", "Widgets") => "Widgets",
        ("ja", "Widgets") => "ウィジェット",
        ("ko", "Widgets") => "위젯",
        ("zh", "Widgets") => "小组件",

        ("es", "Wallpaper") => "Fondo animado",
        ("fr", "Wallpaper") => "Fond d'écran",
        ("de", "Wallpaper") => "Hintergrund",
        ("ja", "Wallpaper") => "壁紙",
        ("ko", "Wallpaper") => "배경화면",
        ("zh", "Wallpaper") => "壁纸",

        ("es", "Calls") => "Llamadas",
        ("fr", "Calls") => "Appels",
        ("de", "Calls") => "Anrufe",
        ("ja", "Calls") => "通話",
        ("ko", "Calls") => "통화",
        ("zh", "Calls") => "通话",

        ("es", "Streaming") => "Streaming",
        ("fr", "Streaming") => "Diffusion",
        ("de", "Streaming") => "Streaming",
        ("ja", "Streaming") => "配信",
        ("ko", "Streaming") => "스트리밍",
        ("zh", "Streaming") => "直播",

        ("es", "Gaming") => "Juegos",
        ("fr", "Gaming") => "Jeu",
        ("de", "Gaming") => "Gaming",
        ("ja", "Gaming") => "ゲーム",
        ("ko", "Gaming") => "게이밍",
        ("zh", "Gaming") => "游戏",

        ("es", "AI agents") => "Agentes IA",
        ("fr", "AI agents") => "Agents IA",
        ("de", "AI agents") => "KI-Agenten",
        ("ja", "AI agents") => "AI エージェント",
        ("ko", "AI agents") => "AI 에이전트",
        ("zh", "AI agents") => "AI 代理",

        ("es", "Tools") => "Herramientas",
        ("fr", "Tools") => "Outils",
        ("de", "Tools") => "Werkzeuge",
        ("ja", "Tools") => "ツール",
        ("ko", "Tools") => "도구",
        ("zh", "Tools") => "工具",

        ("es", "Keys") => "Atajos",
        ("fr", "Keys") => "Raccourcis",
        ("de", "Keys") => "Tasten",
        ("ja", "Keys") => "ショートカット",
        ("ko", "Keys") => "단축키",
        ("zh", "Keys") => "快捷键",

        ("es", "About") => "Acerca de",
        ("fr", "About") => "À propos",
        ("de", "About") => "Über",
        ("ja", "About") => "情報",
        ("ko", "About") => "정보",
        ("zh", "About") => "关于",

        // Common Island strings
        ("es", "Clear") => "Borrar",
        ("fr", "Clear") => "Effacer",
        ("de", "Clear") => "Leeren",
        ("ja", "Clear") => "消去",
        ("ko", "Clear") => "지우기",
        ("zh", "Clear") => "清除",

        ("es", "All quiet") => "Todo tranquilo",
        ("fr", "All quiet") => "Tout est calme",
        ("de", "All quiet") => "Alles ruhig",
        ("ja", "All quiet") => "通知はありません",
        ("ko", "All quiet") => "알림이 없습니다",
        ("zh", "All quiet") => "暂无通知",

        ("es", "Send to phone") => "Enviar al teléfono",
        ("fr", "Send to phone") => "Envoyer au téléphone",
        ("de", "Send to phone") => "Ans Handy senden",
        ("ja", "Send to phone") => "スマホへ送信",
        ("ko", "Send to phone") => "휴대폰으로 보내기",
        ("zh", "Send to phone") => "发送到手机",

        ("es", "Drop files here") => "Suelta archivos aquí",
        ("fr", "Drop files here") => "Déposez des fichiers ici",
        ("de", "Drop files here") => "Dateien hier ablegen",
        ("ja", "Drop files here") => "ファイルをここにドロップ",
        ("ko", "Drop files here") => "여기에 파일 놓기",
        ("zh", "Drop files here") => "将文件拖放到此处",

        ("es", "Volume") => "Volumen",
        ("fr", "Volume") => "Volume",
        ("de", "Volume") => "Lautstärke",
        ("ja", "Volume") => "音量",
        ("ko", "Volume") => "볼륨",
        ("zh", "Volume") => "音量",

        ("es", "Brightness") => "Brillo",
        ("fr", "Brightness") => "Luminosité",
        ("de", "Brightness") => "Helligkeit",
        ("ja", "Brightness") => "明るさ",
        ("ko", "Brightness") => "밝기",
        ("zh", "Brightness") => "亮度",

        _ => key,
    }
}
