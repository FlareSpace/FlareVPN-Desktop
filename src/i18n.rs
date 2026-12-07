use crate::app::VpnStatus;

/// Minimal built-in localization for the first GPUI version. The Tauri app
/// keeps using i18next; this module intentionally mirrors its Russian and
/// English strings so both clients look the same.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Language {
    En,
    Ru,
}

#[derive(Clone, Copy)]
pub struct HomeStrings {
    pub search: &'static str,
    pub no_results: &'static str,
    pub connect: &'static str,
    pub disconnect: &'static str,
    pub cancel: &'static str,
    pub download: &'static str,
    pub upload: &'static str,
    pub session: &'static str,
    pub speed_unit: &'static str,
    pub traffic_remaining: &'static str,
    pub manual: &'static str,
    pub edit: &'static str,
    pub subscription_name: &'static str,
    pub subscription_url: &'static str,
    pub support: &'static str,
    pub add_profile: &'static str,
    pub add_manually: &'static str,
    pub add: &'static str,
    pub save: &'static str,
    pub source: &'static str,
    pub source_example: &'static str,
    pub journal: &'static str,
    pub operation_failed: &'static str,
    pub refresh_subscription: &'static str,
    pub check_ping: &'static str,
    pub subscription_menu: &'static str,
    pub connection_mode: &'static str,
    pub menu: &'static str,
    pub minimize: &'static str,
    pub maximize: &'static str,
    pub journal_empty: &'static str,
    pub show_more: &'static str,
}

#[derive(Clone, Copy)]
pub struct Translations {
    pub settings: &'static str,
    pub about: &'static str,
    pub about_description: &'static str,
    pub profiles: &'static str,
    pub close: &'static str,
    pub back_to_profiles: &'static str,

    pub tray_open: &'static str,
    pub tray_connect: &'static str,
    pub tray_disconnect: &'static str,
    pub tray_quit: &'static str,

    pub vpn_settings: &'static str,
    pub basic: &'static str,
    pub advanced: &'static str,
    pub routing: &'static str,
    pub app_settings: &'static str,
    pub ping: &'static str,
    pub subscriptions: &'static str,
    pub appearance: &'static str,
    pub personalization: &'static str,
    pub language: &'static str,
    pub flare_vpn: &'static str,
    pub management: &'static str,

    pub status_disconnected: &'static str,
    pub status_connecting: &'static str,
    pub status_connected: &'static str,
    pub status_disconnecting: &'static str,

    pub no_profiles: &'static str,
    pub no_profile: &'static str,
    pub mode_mixed: &'static str,
    pub mode_proxy: &'static str,
    pub mode_tun: &'static str,
    pub delete: &'static str,

    pub placeholder_title: &'static str,
    pub placeholder_body: &'static str,

    pub clipboard_button: &'static str,
    pub server_list: &'static str,
    pub added: &'static str,
    pub import_failed: &'static str,
    pub subscription_updated: &'static str,
    pub update_failed: &'static str,
    pub subscription_deleted: &'static str,
    pub ping_timeout: &'static str,
    pub ping_error: &'static str,
    pub ping_no_address: &'static str,
    pub expires: &'static str,
    pub update: &'static str,

    pub adv_tab: AdvancedStrings,
    pub basic_tab: BasicStrings,
    pub ping_tab: PingTabStrings,
    pub subs_tab: SubsTabStrings,
    pub language_tab: LanguageStrings,
    pub common: CommonStrings,
    pub home: HomeStrings,
}

/// Strings of the Advanced tab. Field names mirror the Tauri locale keys
/// (`advancedTab.*`) so translations stay in sync between the two clients.
#[derive(Clone, Copy)]
pub struct AdvancedStrings {
    pub fragmentation_title: &'static str,
    pub fragmentation: &'static str,
    pub fallback: &'static str,
    pub fallback_enable: &'static str,
    pub fallback_disable: &'static str,
    pub timeout: &'static str,
    pub fragmentation_desc: &'static str,
    pub mux_title: &'static str,
    pub mux: &'static str,
    pub method: &'static str,
    pub concurrency: &'static str,
    pub add_padding: &'static str,
    pub mux_desc: &'static str,
    pub tls_spoof_title: &'static str,
    pub tls_spoof: &'static str,
    pub tls_spoof_domain: &'static str,
    pub tls_spoof_method: &'static str,
    pub tls_spoof_placeholder: &'static str,
    pub tls_spoof_desc: &'static str,
    pub fingerprint_title: &'static str,
    pub tls_fingerprint: &'static str,
    pub fingerprint_desc: &'static str,
    pub remote_dns_title: &'static str,
    pub remote_dns: &'static str,
    pub custom_dns: &'static str,
    pub custom_dns_label: &'static str,
    pub custom_dns_placeholder: &'static str,
    pub custom_dns_hint: &'static str,
    pub use_doh: &'static str,
    pub strictly_tun: &'static str,
    pub fake_ip_title: &'static str,
    pub enable_fake_ip: &'static str,
    pub fake_ip_desc: &'static str,
    pub chain_title: &'static str,
    pub reset_chain: &'static str,
    pub chain_desc: &'static str,
    pub mtu_title: &'static str,
    pub mtu: &'static str,
    pub mtu_desc: &'static str,
    pub stack_title: &'static str,
    pub stack_use: &'static str,
    pub stack_desc_mixed: &'static str,
    pub stack_desc_system: &'static str,
    pub stack_desc_gvisor: &'static str,
}

#[derive(Clone, Copy)]
pub struct BasicStrings {
    pub split_title: &'static str,
    pub split_desc: &'static str,
    pub split_proxy_notice: &'static str,
    pub mode: &'static str,
    pub mode_whitelist: &'static str,
    pub mode_blacklist: &'static str,
    pub mode_whitelist_desc: &'static str,
    pub mode_blacklist_desc: &'static str,
    pub applications: &'static str,
    pub domains: &'static str,
    pub entries: &'static str,
    pub change: &'static str,
    pub app_placeholder: &'static str,
    pub domain_placeholder: &'static str,
    pub app_hint: &'static str,
    pub domain_hint: &'static str,
    pub running_apps: &'static str,
    pub search_apps: &'static str,
    pub refresh: &'static str,
    pub no_processes: &'static str,
    pub empty_apps: &'static str,
    pub empty_domains: &'static str,
    pub saved: &'static str,
    pub close_to_tray_title: &'static str,
    pub close_to_tray_desc: &'static str,
    pub expand_subscriptions_title: &'static str,
    pub expand_subscriptions_desc: &'static str,
    pub binding_ping_title: &'static str,
    pub binding_ping_desc: &'static str,
    pub binding_chain_title: &'static str,
    pub binding_chain_desc: &'static str,
    pub binding_none: &'static str,
    pub bindings_title: &'static str,
}

#[derive(Clone, Copy)]
pub struct PingTabStrings {
    pub title: &'static str,
    pub ping_type: &'static str,
    pub via_proxy: &'static str,
    pub proxy_desc: &'static str,
    pub tcp_desc: &'static str,
    pub icmp_desc: &'static str,
    pub test_url: &'static str,
    pub test_url_desc: &'static str,
    pub display: &'static str,
    pub style: &'static str,
    pub style_time: &'static str,
    pub style_icon: &'static str,
    pub style_both: &'static str,
    pub timeout: &'static str,
    pub sec: &'static str,
}

#[derive(Clone, Copy)]
pub struct SubsTabStrings {
    pub title: &'static str,
    pub auto_update: &'static str,
    pub update_interval: &'static str,
    pub update_interval_desc: &'static str,
    pub force_auto_update: &'static str,
    pub force_auto_update_desc: &'static str,
    pub update_every_secs: &'static str,
    pub timeout: &'static str,
    pub timeout_desc: &'static str,
    pub user_agent: &'static str,
    pub user_agent_label: &'static str,
    pub data_management: &'static str,
    pub send_hwid: &'static str,
    pub send_hwid_desc: &'static str,
    pub send_os: &'static str,
    pub send_os_desc: &'static str,
    pub send_model: &'static str,
    pub send_model_desc: &'static str,
    pub auto_update_success: &'static str,
}

#[derive(Clone, Copy)]
pub struct CommonStrings {
    pub yes: &'static str,
    pub no: &'static str,
    pub auto: &'static str,
}

#[derive(Clone, Copy)]
pub struct LanguageStrings {
    pub application_language: &'static str,
    pub auto: &'static str,
    pub english: &'static str,
    pub russian: &'static str,
}

const EN: Translations = Translations {
    settings: "Settings",
    about: "About",
    about_description: "Flare VPN for desktop",
    profiles: "Profiles",
    home: HomeStrings {
        search: "Find a profile",
        no_results: "No results",
        connect: "Connect",
        disconnect: "Disconnect",
        cancel: "Cancel",
        download: "Download",
        upload: "Upload",
        session: "Session",
        speed_unit: "MB/s",
        traffic_remaining: "Traffic remaining",
        manual: "Enter manually",
        edit: "Edit",
        subscription_name: "Subscription name",
        subscription_url: "Subscription URL",
        support: "Support",
        add_profile: "Add a profile",
        add_manually: "Add manually",
        add: "Add",
        save: "Save",
        source: "Profile or subscription link",
        source_example: "vless://… or https://…",
        journal: "Journal",
        operation_failed: "Operation failed",
        refresh_subscription: "Refresh subscription",
        check_ping: "Check ping",
        subscription_menu: "Subscription menu",
        connection_mode: "Connection mode",
        menu: "Menu",
        minimize: "Minimize",
        maximize: "Maximize",
        journal_empty: "No events yet",
        show_more: "Show more",
    },
    close: "Close",
    back_to_profiles: "Home",

    tray_open: "Open Flare VPN",
    tray_connect: "Connect",
    tray_disconnect: "Disconnect",
    tray_quit: "Close Flare VPN",

    vpn_settings: "Connection",
    basic: "Basic",
    advanced: "Advanced",
    routing: "Routing",
    app_settings: "Service",
    ping: "Ping",
    subscriptions: "Subscriptions",
    appearance: "Interface",
    personalization: "Personalization",
    language: "Language",
    flare_vpn: "System",
    management: "Management",

    status_disconnected: "Disconnected",
    status_connecting: "Connecting...",
    status_connected: "Connected",
    status_disconnecting: "Disconnecting...",

    no_profiles: "No profiles added yet!",
    no_profile: "No profile selected",
    mode_mixed: "Mixed",
    mode_proxy: "Proxy",
    mode_tun: "TUN",
    delete: "Delete",

    placeholder_title: "Section in development",
    placeholder_body: "This section is stubbed in the GPUI version for now.",

    clipboard_button: "Clipboard",
    server_list: "Server list",
    added: "Added",
    import_failed: "Import failed",
    subscription_updated: "Subscription updated",
    update_failed: "Update failed",
    subscription_deleted: "Subscription deleted",
    ping_timeout: "timeout",
    ping_error: "error",
    ping_no_address: "no address",
    expires: "Expires",
    update: "Update",

    adv_tab: AdvancedStrings {
        fragmentation_title: "Fragmentation",
        fragmentation: "Fragmentation",
        fallback: "Fallback",
        fallback_enable: "Enable",
        fallback_disable: "Disable",
        timeout: "Timeout",
        fragmentation_desc: "Splitting large data packets into smaller parts. Helps in bypassing DPI blocking.",
        mux_title: "Mux",
        mux: "Mux",
        method: "Method",
        concurrency: "Concurrency",
        add_padding: "Add noise",
        mux_desc: "Combines multiple requests into one connection. Reduces latency for creating new connections and speeds up loading.",
        tls_spoof_title: "TLS Spoof",
        tls_spoof: "TLS Spoof",
        tls_spoof_domain: "Spoof Domain",
        tls_spoof_method: "Spoof Method",
        tls_spoof_placeholder: "e.g. google.com",
        tls_spoof_desc: "SNI spoofing for bypassing blocks. Sends a fake ClientHello with a whitelisted domain before the real one. Requires administrator privileges and a TLS profile with SNI.",
        fingerprint_title: "Fingerprint",
        tls_fingerprint: "TLS Fingerprint",
        fingerprint_desc: "Masks your TLS traffic as selected browser/client. If Auto is selected, fingerprint will be taken from configuration.",
        remote_dns_title: "Remote DNS",
        remote_dns: "Remote DNS",
        custom_dns: "Custom",
        custom_dns_label: "Custom DNS Address",
        custom_dns_placeholder: "e.g. 1.1.1.1, https://dns.google/dns-query, tls://dns.google",
        custom_dns_hint: "Supported schemes: https:// (DoH), tls:// or dot:// (DoT), quic:// or doq:// (DoQ), udp://, tcp://, or plain IP/domain.",
        use_doh: "Use DoH",
        strictly_tun: "DNS via tunnel only",
        fake_ip_title: "Fake DNS (Fake IP)",
        enable_fake_ip: "Enable Fake IP",
        fake_ip_desc: "Instantly returns a fake IP for a domain without waiting for DNS server response. Prevents DNS leaks.",
        chain_title: "Chain Management",
        reset_chain: "Reset chain after disconnection",
        chain_desc: "Automatically clear proxy chain after stopping VPN.",
        mtu_title: "MTU Adjustment",
        mtu: "MTU",
        mtu_desc: "Maximum size of a single data packet (in bytes) that can be transmitted at one time.",
        stack_title: "Network Stack",
        stack_use: "Use",
        stack_desc_mixed: "Medium compatibility, supports most tunnel settings, high power consumption.",
        stack_desc_system: "Low compatibility, does not support fragmentation and some other tunnel settings, low power consumption.",
        stack_desc_gvisor: "High compatibility, supports all tunnel settings, medium power consumption.",
    },

    basic_tab: BasicStrings {
        split_title: "Split tunneling",
        split_desc: "Control which apps and domains use the VPN.",
        split_proxy_notice: "Split tunneling works in TUN and Mixed modes.",
        mode: "Mode",
        mode_whitelist: "Whitelist",
        mode_blacklist: "Blacklist",
        mode_whitelist_desc: "Only the selected entries go through the tunnel. Everything else connects directly.",
        mode_blacklist_desc: "The selected entries connect directly. Everything else goes through the tunnel.",
        applications: "Applications",
        domains: "Domains",
        entries: "Applications and domains",
        change: "Change",
        app_placeholder: "Process name, e.g. chrome",
        domain_placeholder: "Domain or IP, e.g. example.com",
        app_hint: "Matches the executable name on Windows and Linux. The .exe suffix is optional.",
        domain_hint: "A domain also covers its subdomains. IP addresses are matched exactly.",
        running_apps: "Running applications",
        search_apps: "Search applications",
        refresh: "Refresh",
        no_processes: "No applications found",
        empty_apps: "No applications yet",
        empty_domains: "No domains yet",
        saved: "Split tunneling settings saved",
        close_to_tray_title: "Close to tray",
        close_to_tray_desc: "Keep Flare VPN running in the system tray when the window is closed.",
        expand_subscriptions_title: "Expand subscriptions on launch",
        expand_subscriptions_desc: "Show subscription cards expanded when Flare VPN starts.",
        binding_ping_title: "Ping profile",
        binding_ping_desc: "Modifier held while left-clicking a profile to check its latency.",
        binding_chain_title: "Proxy chain",
        binding_chain_desc: "Modifier held while right-clicking a profile to add or remove a chain hop.",
        binding_none: "None",
        bindings_title: "Profile actions",
    },

    ping_tab: PingTabStrings {
        title: "Ping Settings",
        ping_type: "Ping Type",
        via_proxy: "via proxy",
        proxy_desc: "Checks full HTTP request time through proxy, tests real latency, most accurate method.",
        tcp_desc: "Checks the port opening speed on the server and whether it is ready to accept connections.",
        icmp_desc: "Checks if the server is reachable, used for basic server connectivity testing.",
        test_url: "Test-URL",
        test_url_desc: "This parameter determines which link is used to check latency.",
        display: "Ping Display",
        style: "Style",
        style_time: "Time",
        style_icon: "Icon",
        style_both: "Time and Icon",
        timeout: "Timeout",
        sec: "sec",
    },

    subs_tab: SubsTabStrings {
        title: "Subscriptions",
        auto_update: "Auto-update",
        update_interval: "Update Interval",
        update_interval_desc: "Updates subscriptions based on their defined interval, e.g., Update 1h.",
        force_auto_update: "Auto-update",
        force_auto_update_desc: "Forces update of all subscriptions at a set interval, e.g., once per 3600 seconds.",
        update_every_secs: "Update every (sec)",
        timeout: "Auto-update Timeout",
        timeout_desc: "Sets the maximum wait time for a response when updating a subscription.",
        user_agent: "User-Agent Settings",
        user_agent_label: "User-Agent",
        data_management: "Data Management",
        send_hwid: "Send HWID",
        send_hwid_desc: "HWID is an identifier binding the subscription to your device. It is sent to the subscription provider and allows re-importing without consuming device limits.",
        send_os: "Send OS",
        send_os_desc: "Send real operating system data.",
        send_model: "Send Model",
        send_model_desc: "Send real device model data.",
        auto_update_success: "{{count}} subscriptions have been updated",
    },

    common: CommonStrings {
        yes: "Yes",
        no: "No",
        auto: "Auto",
    },

    language_tab: LanguageStrings {
        application_language: "Application language",
        auto: "Auto (system)",
        english: "English",
        russian: "Русский",
    },
};

const RU: Translations = Translations {
    settings: "Настройки",
    about: "О приложении",
    about_description: "Flare VPN для компьютеров",
    profiles: "Профили",
    home: HomeStrings {
        search: "Найти профиль",
        no_results: "Ничего не найдено",
        connect: "Подключить",
        disconnect: "Отключить",
        cancel: "Отмена",
        download: "Загрузка",
        upload: "Отдача",
        session: "Сессия",
        speed_unit: "МБ/с",
        traffic_remaining: "Осталось трафика",
        manual: "Вручную",
        edit: "Редактировать",
        subscription_name: "Название подписки",
        subscription_url: "URL подписки",
        support: "Поддержка",
        add_profile: "Добавить профиль",
        add_manually: "Добавить вручную",
        add: "Добавить",
        save: "Сохранить",
        source: "Ссылка на профиль или подписку",
        source_example: "vless://… или https://…",
        journal: "Журнал",
        operation_failed: "Ошибка операции",
        refresh_subscription: "Обновить подписку",
        check_ping: "Проверить пинг",
        subscription_menu: "Меню подписки",
        connection_mode: "Режим соединения",
        menu: "Меню",
        minimize: "Свернуть",
        maximize: "Развернуть",
        journal_empty: "Событий пока нет",
        show_more: "Показать ещё",
    },
    close: "Закрыть",
    back_to_profiles: "Главная",

    tray_open: "Открыть Flare VPN",
    tray_connect: "Подключить",
    tray_disconnect: "Отключить",
    tray_quit: "Закрыть Flare VPN",

    vpn_settings: "Подключение",
    basic: "Базовые",
    advanced: "Расширенные",
    routing: "Маршрутизация",
    app_settings: "Сервис",
    ping: "Пинг",
    subscriptions: "Подписки",
    appearance: "Интерфейс",
    personalization: "Персонализация",
    language: "Язык",
    flare_vpn: "Система",
    management: "Управление",

    status_disconnected: "Не подключено",
    status_connecting: "Подключение…",
    status_connected: "Подключено",
    status_disconnecting: "Отключение...",

    no_profiles: "Пока что нет добавленных профилей!",
    no_profile: "Профиль не выбран",
    mode_mixed: "Смешанный",
    mode_proxy: "Proxy",
    mode_tun: "TUN",
    delete: "Удалить",

    placeholder_title: "Раздел в разработке",
    placeholder_body: "В GPUI-версии этот раздел пока является заглушкой.",

    clipboard_button: "Буфер обмена",
    server_list: "Список серверов",
    added: "Добавлено",
    import_failed: "Ошибка импорта",
    subscription_updated: "Подписка обновлена",
    update_failed: "Не удалось обновить",
    subscription_deleted: "Подписка удалена",
    ping_timeout: "таймаут",
    ping_error: "ошибка",
    ping_no_address: "нет адреса",
    expires: "Истекает",
    update: "Обновление",

    adv_tab: AdvancedStrings {
        fragmentation_title: "Фрагментация",
        fragmentation: "Фрагментация",
        fallback: "Откат",
        fallback_enable: "Включить",
        fallback_disable: "Отключить",
        timeout: "Тайм-аут",
        fragmentation_desc: "Разделение больших пакетов данных на более мелкие части. Помогает в обходе блокировок (DPI).",
        mux_title: "Mux",
        mux: "Mux",
        method: "Способ",
        concurrency: "Кол-во потоков",
        add_padding: "Добавить шум",
        mux_desc: "Объединяет несколько запросов в одно соединение. Снижает задержку на создание новых подключений и ускоряет загрузку.",
        tls_spoof_title: "TLS Spoof",
        tls_spoof: "TLS Spoof",
        tls_spoof_domain: "Домен подмены",
        tls_spoof_method: "Метод подмены",
        tls_spoof_placeholder: "например: google.com",
        tls_spoof_desc: "Подмена SNI для обхода блокировок. Отправляет поддельный ClientHello с белым доменом перед настоящим. Требует права администратора и TLS-профиль с SNI.",
        fingerprint_title: "Отпечаток",
        tls_fingerprint: "TLS Отпечаток",
        fingerprint_desc: "Маскирует ваш TLS трафик под выбранный браузер/клиент. Если выбрано Auto, отпечаток будет взят из конфигурации.",
        remote_dns_title: "Remote DNS",
        remote_dns: "Remote DNS",
        custom_dns: "Свой",
        custom_dns_label: "Свой DNS-адрес",
        custom_dns_placeholder: "например: 1.1.1.1, https://dns.google/dns-query, tls://dns.google",
        custom_dns_hint: "Поддерживаемые схемы: https:// (DoH), tls:// или dot:// (DoT), quic:// или doq:// (DoQ), udp://, tcp:// или IP/домен.",
        use_doh: "Использовать DoH",
        strictly_tun: "DNS только через туннель",
        fake_ip_title: "Поддельная DNS (Fake IP)",
        enable_fake_ip: "Включить Fake IP",
        fake_ip_desc: "Мгновенно выдаёт системе «поддельный» адрес для домена, не дожидаясь ответа от DNS-сервера. Предотвращает утечку DNS.",
        chain_title: "Управление цепью",
        reset_chain: "Сбрасывать цепь после отключения",
        chain_desc: "Автоматически очищать цепочку прокси после остановки VPN.",
        mtu_title: "Изменение MTU",
        mtu: "MTU",
        mtu_desc: "Максимальный размер одного пакета данных (в байтах), который может быть передан за один раз.",
        stack_title: "Сетевой стек",
        stack_use: "Использовать",
        stack_desc_mixed: "Средняя совместимость, поддерживает большую часть настроек туннеля, высокое энергопотребление.",
        stack_desc_system: "Низкая совместимость, не поддерживает фрагментацию и ещё некоторые настройки туннеля, низкое энергопотребление.",
        stack_desc_gvisor: "Высокая совместимость, поддерживает все настройки туннеля, среднее энергопотребление.",
    },

    basic_tab: BasicStrings {
        split_title: "Раздельное туннелирование",
        split_desc: "Управляйте тем, какие приложения и домены используют VPN.",
        split_proxy_notice: "Раздельное туннелирование работает в режимах TUN и Смешанный.",
        mode: "Режим",
        mode_whitelist: "Белый список",
        mode_blacklist: "Черный список",
        mode_whitelist_desc: "Через туннель идут только выбранные элементы. Остальное подключается напрямую.",
        mode_blacklist_desc: "Выбранные элементы подключаются напрямую. Остальное идёт через туннель.",
        applications: "Приложения",
        domains: "Домены",
        entries: "Приложения и домены",
        change: "Изменить",
        app_placeholder: "Имя процесса, например chrome",
        domain_placeholder: "Домен или IP, например example.com",
        app_hint: "Совпадает с именем исполняемого файла в Windows и Linux. Суффикс .exe необязателен.",
        domain_hint: "Домен также покрывает поддомены. IP-адреса сравниваются точно.",
        running_apps: "Запущенные приложения",
        search_apps: "Поиск приложений",
        refresh: "Обновить",
        no_processes: "Приложения не найдены",
        empty_apps: "Приложения пока не добавлены",
        empty_domains: "Домены пока не добавлены",
        saved: "Настройки раздельного туннелирования сохранены",
        close_to_tray_title: "Сворачивать в трей",
        close_to_tray_desc: "При закрытии окна Flare VPN продолжит работать в системном трее.",
        expand_subscriptions_title: "Разворачивать подписки при запуске",
        expand_subscriptions_desc: "Показывать карточки подписок развёрнутыми при запуске Flare VPN.",
        binding_ping_title: "Пинг профиля",
        binding_ping_desc: "Модификатор, удерживаемый при клике левой кнопкой по профилю для проверки задержки.",
        binding_chain_title: "Цепочка прокси",
        binding_chain_desc: "Модификатор, удерживаемый при клике правой кнопкой по профилю для добавления или удаления звена цепочки.",
        binding_none: "Нет",
        bindings_title: "Действия с профилями",
    },

    ping_tab: PingTabStrings {
        title: "Настройки пинга",
        ping_type: "Тип пинга",
        via_proxy: "через прокси",
        proxy_desc: "Проверяет время полного прохождения HTTP запроса через прокси, тестирует реальную задержку, самый точный метод.",
        tcp_desc: "Проверяет скорость открытия порта на сервере и готов ли он принимать соединения.",
        icmp_desc: "Проверяет доступен ли сервер, используется для базовой проверки связи с сервером.",
        test_url: "Test-URL",
        test_url_desc: "Данный параметр отвечает за то, какая ссылка будет использована для проверки задержки.",
        display: "Отображение пинга",
        style: "Стиль",
        style_time: "Время",
        style_icon: "Значок",
        style_both: "Время и значок",
        timeout: "Тайм-аут",
        sec: "сек",
    },

    subs_tab: SubsTabStrings {
        title: "Подписки",
        auto_update: "Автообновление",
        update_interval: "Интервал подписок",
        update_interval_desc: "Обновляет подписки по их заданному интервалу, например: Обновление 1 ч.",
        force_auto_update: "Автообновление",
        force_auto_update_desc: "Принудительно обновляет все подписки с заданным интервалом, например, раз в 3600 секунд.",
        update_every_secs: "Обновлять каждые (сек)",
        timeout: "Таймаут автообновления",
        timeout_desc: "Устанавливает максимальное время ожидания ответа при обновлении подписки.",
        user_agent: "Настройки User-Agent",
        user_agent_label: "User-Agent",
        data_management: "Управление данными",
        send_hwid: "Отправка HWID",
        send_hwid_desc: "HWID — идентификатор для привязки подписки к вашему устройству. Передаётся поставщику подписки и позволяет повторно импортировать её без расхода лимита устройств.",
        send_os: "Отправка ОС",
        send_os_desc: "Отправлять реальные данные об операционной системе.",
        send_model: "Отправка модели",
        send_model_desc: "Отправлять реальные данные о модели устройства.",
        auto_update_success: "{{count}} подписок было обновлено",
    },

    common: CommonStrings {
        yes: "Да",
        no: "Нет",
        auto: "Авто",
    },

    language_tab: LanguageStrings {
        application_language: "Язык приложения",
        auto: "Авто (система)",
        english: "English",
        russian: "Русский",
    },
};

impl Language {
    pub fn resolve(preference: &str) -> Self {
        match preference {
            "en" => Self::En,
            "ru" => Self::Ru,
            _ => Self::system(),
        }
    }

    pub fn system() -> Self {
        sys_locale::get_locale()
            .map(|locale| Self::from_locale(&locale))
            .unwrap_or(Self::En)
    }

    fn from_locale(locale: &str) -> Self {
        let normalized = locale.replace('_', "-").to_ascii_lowercase();
        let mut parts = normalized.split('-');
        let language = parts.next().unwrap_or_default();
        let region = parts.find(|part| {
            part.len() == 2
                && part
                    .chars()
                    .all(|character| character.is_ascii_alphabetic())
        });

        let cis = CIS_LANGUAGES.contains(&language)
            || region.is_some_and(|region| CIS_REGIONS.contains(&region));
        if cis {
            Self::Ru
        } else {
            Self::En
        }
    }

    pub fn strings(self) -> &'static Translations {
        match self {
            Self::En => &EN,
            Self::Ru => &RU,
        }
    }

    pub fn status(self, status: VpnStatus) -> &'static str {
        let strings = self.strings();
        match status {
            VpnStatus::Disconnected => strings.status_disconnected,
            VpnStatus::Connecting => strings.status_connecting,
            VpnStatus::Connected => strings.status_connected,
            VpnStatus::Disconnecting => strings.status_disconnecting,
        }
    }
}

const CIS_LANGUAGES: &[&str] = &[
    "ru", "uk", "be", "mo", "kk", "ky", "tg", "tk", "uz", "hy", "az",
];

const CIS_REGIONS: &[&str] = &[
    "ru", "by", "ua", "md", "kz", "kg", "tj", "tm", "uz", "am", "az",
];

#[cfg(test)]
mod tests {
    use super::Language;

    #[test]
    fn resolves_system_locales() {
        assert_eq!(Language::from_locale("ru-RU"), Language::Ru);
        assert_eq!(Language::from_locale("ru"), Language::Ru);
        assert_eq!(Language::from_locale("uk_UA"), Language::Ru);
        assert_eq!(Language::from_locale("ro-MD"), Language::Ru);
        assert_eq!(Language::from_locale("kk-KZ"), Language::Ru);
        assert_eq!(Language::from_locale("az-Latn-AZ"), Language::Ru);
        assert_eq!(Language::from_locale("en-US"), Language::En);
        assert_eq!(Language::from_locale("de-DE"), Language::En);
        assert_eq!(Language::from_locale("sr-Latn-RS"), Language::En);
        assert_eq!(Language::from_locale("C"), Language::En);
    }

    #[test]
    fn explicit_preference_wins_over_system() {
        assert_eq!(Language::resolve("en"), Language::En);
        assert_eq!(Language::resolve("ru"), Language::Ru);
    }
}
