#!/usr/bin/env python3
"""Update all 27 frontend locales with v1.0.5 Web transfer and custom LAN port copy."""

import json
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
LOCALES_DIR = ROOT / "src" / "shared" / "locales"

ENGLISH = {
    "navigation": {
        "web-transfer": "Web Transfer",
    },
    "lan-devices": {
        "port-label": "LAN port (1024–65535)",
        "port-save": "Save port",
        "port-reset": "Reset 6767",
        "port-saved": "LAN port updated to {port}",
    },
    "lan-diagnostic": {
        "port-unreachable-title": "LAN port unreachable",
        "port-unreachable-advice": "Make sure Rayload is running on the target device and its LAN port is allowed by the firewall.",
    },
    "web-transfer": {
        "title": "Web File Transfer",
        "description": "Exchange files over the local network with any browser or another Rayload device without full pairing.",
        "service-title": "Enable Web Transfer service",
        "security-warning": "Local HTTP transfer is unencrypted. Use only on trusted Wi-Fi and avoid transferring sensitive credentials.",
        "pairing-code": "8-character pairing code",
        "code-expires": "Expires in {time}",
        "refresh-code": "Refresh code",
        "open-browser": "Open in browser",
        "open-folder": "Open folder",
        "revoke-sessions": "Revoke all sessions ({count})",
        "sessions-revoked": "All browser sessions revoked",
        "receive-dir": "Receive folder",
        "tab-local": "This device & inbox",
        "tab-remote": "Connect another device",
        "incoming-uploads": "Incoming browser uploads",
        "shared-files": "Available files",
        "add-files": "Add files",
        "imported-count": "Added {count} file(s) to WebTransfer",
        "files-empty": "No files available yet.",
        "source-task": "Completed task",
        "source-received": "WebTransfer",
        "remote-hint": "Enter another device's Web Transfer address and 8-character code, or scan its QR code.",
        "remote-address": "Device address (e.g. http://192.168.1.25:6767)",
        "remote-connect": "Connect",
        "scan-qr": "Scan QR",
        "qr-invalid": "This QR code is not a valid Web Transfer link.",
        "remote-connected": "Connected to remote Web Transfer",
        "remote-send-files": "Send files",
        "remote-disconnect": "Disconnect",
        "remote-upload-done": "Files sent to remote device",
        "remote-download-done": "Saved {name} to WebTransfer",
        "download": "Download",
    },
}

TRANSLATIONS = {
    "zh-CN": {
        "navigation": {
            "web-transfer": "Web 互传",
        },
        "lan-devices": {
            "port-label": "LAN 服务端口（1024–65535）",
            "port-save": "应用端口",
            "port-reset": "恢复 6767",
            "port-saved": "LAN 端口已更新为 {port}",
        },
        "lan-diagnostic": {
            "port-unreachable-title": "服务端口不通",
            "port-unreachable-advice": "请检查对方应用是否正在运行，以及防火墙是否放行对应的局域网端口。",
        },
        "web-transfer": {
            "title": "Web 文件互传",
            "description": "在局域网内通过任意浏览器或另一台 Rayload 临时收发文件，无需完整配对。",
            "service-title": "开启 Web 互传服务",
            "security-warning": "局域网 HTTP 传输未加密，请仅在可信 Wi-Fi 中使用，勿传输敏感凭据文件。",
            "pairing-code": "8 位一次性配对码",
            "code-expires": "{time} 后失效",
            "refresh-code": "刷新配对码",
            "open-browser": "在浏览器中打开",
            "open-folder": "打开目录",
            "revoke-sessions": "撤销所有会话 ({count})",
            "sessions-revoked": "已撤销全部浏览器会话",
            "receive-dir": "接收目录",
            "tab-local": "本机共享与接收",
            "tab-remote": "连接其他设备",
            "incoming-uploads": "正在接收浏览器上传",
            "shared-files": "可下载文件",
            "add-files": "添加文件",
            "imported-count": "已添加 {count} 个文件到 WebTransfer",
            "files-empty": "暂无可共享或已接收的文件。",
            "source-task": "已完成任务",
            "source-received": "WebTransfer",
            "remote-hint": "输入另一台设备的 Web 互传地址与 8 位配对码，或直接扫描其二维码。",
            "remote-address": "设备地址（如 http://192.168.1.25:6767）",
            "remote-connect": "连接",
            "scan-qr": "扫码连接",
            "qr-invalid": "这不是有效的 Web 互传二维码。",
            "remote-connected": "已连接到对方 Web 互传",
            "remote-send-files": "发送文件",
            "remote-disconnect": "断开连接",
            "remote-upload-done": "文件已发送至对方设备",
            "remote-download-done": "已保存 {name} 到 WebTransfer",
            "download": "下载",
        },
    },
    "zh-TW": {
        "navigation": {
            "web-transfer": "Web 互傳",
        },
        "lan-devices": {
            "port-label": "LAN 服務連接埠（1024–65535）",
            "port-save": "套用連接埠",
            "port-reset": "恢復 6767",
            "port-saved": "LAN 連接埠已更新為 {port}",
        },
        "lan-diagnostic": {
            "port-unreachable-title": "服務連接埠無法連線",
            "port-unreachable-advice": "請檢查對方應用是否正在執行，以及防火牆是否允許對應的區域網路連接埠。",
        },
        "web-transfer": {
            "title": "Web 檔案互傳",
            "description": "在區域網路內透過任意瀏覽器或另一台 Rayload 臨時收發檔案，無需完整配對。",
            "service-title": "開啟 Web 互傳服務",
            "security-warning": "區域網路 HTTP 傳輸未加密，請僅在可信 Wi-Fi 中使用，勿傳輸敏感憑證檔案。",
            "pairing-code": "8 位一次性配對碼",
            "code-expires": "{time} 後失效",
            "refresh-code": "重新整理配對碼",
            "open-browser": "在瀏覽器中開啟",
            "open-folder": "開啟資料夾",
            "revoke-sessions": "撤銷所有工作階段 ({count})",
            "sessions-revoked": "已撤銷全部瀏覽器工作階段",
            "receive-dir": "接收資料夾",
            "tab-local": "本機分享與接收",
            "tab-remote": "連線其他裝置",
            "incoming-uploads": "正在接收瀏覽器上傳",
            "shared-files": "可下載檔案",
            "add-files": "新增檔案",
            "imported-count": "已新增 {count} 個檔案至 WebTransfer",
            "files-empty": "尚無可分享或已接收的檔案。",
            "source-task": "已完成任務",
            "source-received": "WebTransfer",
            "remote-hint": "輸入另一台裝置的 Web 互傳位址與 8 位配對碼，或直接掃描其 QR Code。",
            "remote-address": "裝置位址（如 http://192.168.1.25:6767）",
            "remote-connect": "連線",
            "scan-qr": "掃碼連線",
            "qr-invalid": "這不是有效的 Web 互傳 QR Code。",
            "remote-connected": "已連線至對方 Web 互傳",
            "remote-send-files": "傳送檔案",
            "remote-disconnect": "中斷連線",
            "remote-upload-done": "檔案已傳送至對方裝置",
            "remote-download-done": "已儲存 {name} 至 WebTransfer",
            "download": "下載",
        },
    },
}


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
        override = TRANSLATIONS.get(locale, {})
        for section, keys in ENGLISH.items():
            target = data.get(section)
            if not isinstance(target, dict):
                target = {}
            for key, en_val in keys.items():
                target[key] = override.get(section, {}).get(key, en_val)
            data[section] = target
        messages_path.write_text(
            json.dumps(data, indent=2, ensure_ascii=False) + "\n",
            encoding="utf-8",
        )
        updated += 1
    print(f"Updated {updated} locales with web-transfer and LAN port keys.")


if __name__ == "__main__":
    main()
