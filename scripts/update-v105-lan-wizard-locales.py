#!/usr/bin/env python3
"""Update all 27 frontend locales with v1.0.5 LAN wizard and diagnostic copy."""

import json
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
LOCALES_DIR = ROOT / "src" / "shared" / "locales"

ENGLISH = {
    "lan-wizard": {
        "connect-device": "Connect device",
        "entry-hint": "Use the guided wizard to scan, scan QR, or enter an address and diagnose issues.",
        "title": "Connect LAN device",
        "subtitle": "Guided pairing on the local network",
        "step-prepare": "Prepare",
        "step-method": "Method",
        "step-verify": "Verify",
        "step-wait": "Confirm",
        "step-finish": "Finish",
        "local-device": "This device",
        "local-port": "LAN API port",
        "local-credentials": "Host credentials",
        "credentials-missing": "Not configured",
        "credentials-missing-hint": "Set local admin credentials first so other devices can also pair back.",
        "go-configure": "Configure now",
        "local-permission": "Local network permission",
        "permission-granted": "Granted",
        "permission-denied": "Denied",
        "grant-permission": "Grant access",
        "open-settings": "Open app settings",
        "method-manual": "Manual address",
        "scan-hint": "Select a discovered device on your network.",
        "rescan": "Rescan",
        "scanning": "Scanning local network...",
        "qr-method-hint": "Scan the pairing QR code displayed on the other Rayload device.",
        "manual-hint": "Enter the target device's IP address or host name.",
        "peer-fingerprint": "Public key fingerprint",
        "wait-prompt": "Please approve this request on {name}",
        "wait-countdown": "Waiting for approval ({seconds}s remaining)",
        "test-task-toggle": "Send a test download task (optional)",
        "test-task-placeholder": "https://example.com/file.bin",
        "test-task-send": "Send task",
        "test-task-sent": "Test task sent",
        "retry": "Retry",
        "back-edit": "Go back and edit",
        "back": "Back",
        "next": "Next",
        "done": "Done",
    },
    "lan-diagnostic": {
        "ok-title": "Device is ready",
        "ok-advice": "Connection and credentials verified.",
        "invalid-address-title": "Invalid device address",
        "invalid-address-advice": "Check the IP address, host name, or QR code and try again.",
        "permission-denied-title": "Local network permission denied",
        "permission-denied-advice": "Allow local network access in system settings so Rayload can reach peers.",
        "subnet-mismatch-title": "Different network subnet",
        "subnet-mismatch-advice": "Confirm both devices are connected to the same Wi-Fi or subnet.",
        "port-unreachable-title": "Port 6767 unreachable",
        "port-unreachable-advice": "Make sure Rayload is running on the target device and port 6767 is allowed by the firewall.",
        "service-unreachable-title": "LAN service did not respond",
        "service-unreachable-advice": "Ask the other device to open the LAN devices page and keep Rayload in the foreground.",
        "service-not-configured-title": "Target device credentials not configured",
        "service-not-configured-advice": "Set an admin username and password on the target device's LAN page first.",
        "invalid-credentials-title": "Incorrect username or password",
        "invalid-credentials-advice": "Check the admin username and password shown on the target device.",
        "fingerprint-mismatch-title": "Device fingerprint mismatch",
        "fingerprint-mismatch-advice": "The device identity changed unexpectedly. Cancel and verify you are connecting to the right device.",
        "rejected-title": "Pairing request rejected",
        "rejected-advice": "The target device declined the pairing request. Confirm with the other device and retry.",
        "timed-out-title": "Confirmation timed out",
        "timed-out-advice": "The 90-second approval window expired. Retry and tap Approve on the other device.",
        "cancelled-title": "Pairing cancelled",
        "cancelled-advice": "The pairing attempt was cancelled and no device record was saved.",
    },
}

TRANSLATIONS = {
    "zh-CN": {
        "lan-wizard": {
            "connect-device": "连接设备",
            "entry-hint": "通过连接向导自动检测权限与网络，支持搜索局域网、扫码或手动输入地址。",
            "title": "连接局域网设备",
            "subtitle": "按步骤完成检测、核对指纹与配对",
            "step-prepare": "本机准备",
            "step-method": "选择方式",
            "step-verify": "核对身份",
            "step-wait": "对方确认",
            "step-finish": "完成",
            "local-device": "本机名称",
            "local-port": "LAN API 端口",
            "local-credentials": "本机配对凭据",
            "credentials-missing": "未配置",
            "credentials-missing-hint": "尚未配置本机管理账号，建议先配置以便对方设备反向连接。",
            "go-configure": "去配置",
            "local-permission": "局域网权限",
            "permission-granted": "已允许",
            "permission-denied": "已拒绝",
            "grant-permission": "请求权限",
            "open-settings": "去系统设置",
            "method-manual": "手动地址",
            "scan-hint": "选择同一网络下发现的 Rayload 设备。",
            "rescan": "重新扫描",
            "scanning": "正在扫描局域网...",
            "qr-method-hint": "扫描另一台 Rayload 设备上展示的配对二维码。",
            "manual-hint": "输入对方设备的 IP 地址或主机名。",
            "peer-fingerprint": "公钥指纹",
            "wait-prompt": "请在 {name} 上确认本次配对",
            "wait-countdown": "等待对方确认（剩余 {seconds} 秒）",
            "test-task-toggle": "发送测试任务验证连接（可选）",
            "test-task-placeholder": "https://example.com/file.bin",
            "test-task-send": "发送测试任务",
            "test-task-sent": "测试任务已发送",
            "retry": "重试",
            "back-edit": "返回修改",
            "back": "上一步",
            "next": "下一步",
            "done": "完成",
        },
        "lan-diagnostic": {
            "ok-title": "设备连接就绪",
            "ok-advice": "网络连通与账号验证已通过。",
            "invalid-address-title": "设备地址无效",
            "invalid-address-advice": "请检查 IP 地址、主机名或二维码内容后重试。",
            "permission-denied-title": "局域网权限被拒绝",
            "permission-denied-advice": "请前往系统设置开启本应用的局域网权限。",
            "subnet-mismatch-title": "不在同一网段",
            "subnet-mismatch-advice": "请确认两台设备连接的是同一个 Wi-Fi 或子网。",
            "port-unreachable-title": "6767 端口不通",
            "port-unreachable-advice": "请检查对方应用是否正在运行，以及防火墙是否放行 6767 端口。",
            "service-unreachable-title": "对方局域网服务未响应",
            "service-unreachable-advice": "请让对方打开「局域网设备」页并保持应用在前台。",
            "service-not-configured-title": "对方未配置局域网凭据",
            "service-not-configured-advice": "请先在对方设备的「局域网设备」页设置管理账号和密码。",
            "invalid-credentials-title": "配对账号或密码错误",
            "invalid-credentials-advice": "请核对对方设备「本机」设置中的管理账号与密码。",
            "fingerprint-mismatch-title": "公钥指纹不一致",
            "fingerprint-mismatch-advice": "目标身份与预检指纹不符，存在风险，建议取消并重新核对设备。",
            "rejected-title": "对方拒绝了配对请求",
            "rejected-advice": "请在对方设备上确认是否误点了拒绝，确认后可原地重试。",
            "timed-out-title": "等待确认超时",
            "timed-out-advice": "90 秒审批窗口已超时，请点击重试并在对方设备上及时点允许。",
            "cancelled-title": "配对已取消",
            "cancelled-advice": "本次配对已取消，未保存任何设备记录。",
        },
    },
    "zh-TW": {
        "lan-wizard": {
            "connect-device": "連線裝置",
            "entry-hint": "透過連線精靈自動檢查權限與網路，支援搜尋區域網路、掃碼或手動輸入位址。",
            "title": "連線區域網路裝置",
            "subtitle": "依步驟完成檢查、核對指紋與配對",
            "step-prepare": "本機準備",
            "step-method": "選擇方式",
            "step-verify": "核對身分",
            "step-wait": "對方確認",
            "step-finish": "完成",
            "local-device": "本機名稱",
            "local-port": "LAN API 連接埠",
            "local-credentials": "本機配對憑證",
            "credentials-missing": "尚未設定",
            "credentials-missing-hint": "尚未設定本機管理帳號，建議先設定以便對方裝置反向連線。",
            "go-configure": "前往設定",
            "local-permission": "區域網路權限",
            "permission-granted": "已允許",
            "permission-denied": "已拒絕",
            "grant-permission": "請求權限",
            "open-settings": "開啟系統設定",
            "method-manual": "手動位址",
            "scan-hint": "選擇同一網路中發現的 Rayload 裝置。",
            "rescan": "重新掃描",
            "scanning": "正在掃描區域網路...",
            "qr-method-hint": "掃描另一台 Rayload 裝置上顯示的配對 QR Code。",
            "manual-hint": "輸入對方裝置的 IP 位址或主機名稱。",
            "peer-fingerprint": "公鑰指紋",
            "wait-prompt": "請在 {name} 上確認本次配對",
            "wait-countdown": "等待對方確認（剩餘 {seconds} 秒）",
            "test-task-toggle": "傳送測試任務驗證連線（選填）",
            "test-task-placeholder": "https://example.com/file.bin",
            "test-task-send": "傳送測試任務",
            "test-task-sent": "測試任務已傳送",
            "retry": "重試",
            "back-edit": "返回修改",
            "back": "上一步",
            "next": "下一步",
            "done": "完成",
        },
        "lan-diagnostic": {
            "ok-title": "裝置已就緒",
            "ok-advice": "網路連線與帳號驗證已通過。",
            "invalid-address-title": "裝置位址無效",
            "invalid-address-advice": "請檢查 IP 位址、主機名稱或 QR Code 內容後重試。",
            "permission-denied-title": "區域網路權限遭拒",
            "permission-denied-advice": "請前往系統設定開啟本應用的區域網路權限。",
            "subnet-mismatch-title": "不在同一網段",
            "subnet-mismatch-advice": "請確認兩台裝置連線至同一個 Wi-Fi 或子網路。",
            "port-unreachable-title": "6767 連接埠無法連線",
            "port-unreachable-advice": "請檢查對方應用是否正在執行，以及防火牆是否允許 6767 連接埠。",
            "service-unreachable-title": "對方區域網路服務未回應",
            "service-unreachable-advice": "請讓對方開啟「區域網路裝置」頁面並保持應用在前景。",
            "service-not-configured-title": "對方尚未設定區域網路憑證",
            "service-not-configured-advice": "請先在對方裝置的「區域網路裝置」頁面設定管理帳號與密碼。",
            "invalid-credentials-title": "配對帳號或密碼錯誤",
            "invalid-credentials-advice": "請核對對方裝置「本機」設定中的管理帳號與密碼。",
            "fingerprint-mismatch-title": "公鑰指紋不一致",
            "fingerprint-mismatch-advice": "目標身分與預檢指紋不符，建議取消並重新核對裝置。",
            "rejected-title": "對方拒絕了配對請求",
            "rejected-advice": "請確認對方是否誤按拒絕，確認後可原地重試。",
            "timed-out-title": "等待確認逾時",
            "timed-out-advice": "90 秒核准視窗已逾時，請按重試並在對方裝置上及時允許。",
            "cancelled-title": "已取消配對",
            "cancelled-advice": "本次配對已取消，未儲存任何裝置記錄。",
        },
    },
}

REMOVED_LAN_DEVICES_KEYS = [
    "scan-results",
    "discovered-title",
    "discovered-add",
    "paired-short",
    "scan-invalid",
]


def main() -> None:
    updated = 0
    for directory in sorted(LOCALES_DIR.iterdir()):
        if not directory.is_dir():
            continue
        messages_path = directory / "messages.json"
        if not messages_path.exists():
            continue
        locale = directory.name
        data = json.loads(messages_path.read_text(encoding="utf-8"))

        lan_devices = data.get("lan-devices")
        if isinstance(lan_devices, dict):
            for key in REMOVED_LAN_DEVICES_KEYS:
                lan_devices.pop(key, None)

        override = TRANSLATIONS.get(locale, {})
        for section in ("lan-wizard", "lan-diagnostic"):
            existing = data.get(section)
            if not isinstance(existing, dict):
                existing = {}
            merged = dict(existing)
            for key, en_val in ENGLISH[section].items():
                merged[key] = override.get(section, {}).get(key, en_val)
            data[section] = merged

        messages_path.write_text(
            json.dumps(data, indent=2, ensure_ascii=False) + "\n",
            encoding="utf-8",
        )
        updated += 1

    print(f"Updated {updated} locales with lan-wizard and lan-diagnostic keys.")


if __name__ == "__main__":
    main()
