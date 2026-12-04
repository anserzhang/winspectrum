"""从注册表 MMDevices 读出渲染端点的全部属性（名称、状态、驱动）。

用法: python tools\\list_audio_devices.py [guid 过滤]
"""

import sys
import winreg

BASE = r"SOFTWARE\Microsoft\Windows\CurrentVersion\MMDevices\Audio\Render"
STATE = {1: "ACTIVE", 2: "DISABLED", 4: "NOTPRESENT", 8: "UNPLUGGED"}

want = sys.argv[1].lower() if len(sys.argv) > 1 else None

with winreg.OpenKey(winreg.HKEY_LOCAL_MACHINE, BASE) as root:
    idx = 0
    while True:
        try:
            sid = winreg.EnumKey(root, idx)
        except OSError:
            break
        idx += 1
        guid = sid.split("}")[-1].strip("{}").lower()
        if want and want not in guid:
            continue
        props = {}
        try:
            with winreg.OpenKey(root, f"{sid}\\Properties") as pk:
                i = 0
                while True:
                    try:
                        name, val, _ = winreg.EnumValue(pk, i)
                    except OSError:
                        break
                    i += 1
                    props[name] = val
        except OSError as e:
            print(sid, "no properties", e)
            continue
        state = "?"
        desc = ""
        drv = ""
        for k, v in props.items():
            if k.endswith(",6") and isinstance(v, int):
                state = STATE.get(v, str(v))
            if k.endswith(",2") and isinstance(v, str):
                desc = v
            if k.endswith(",4") and isinstance(v, str) and "driver" in v.lower():
                drv = v
        print(f"{guid}")
        print(f"   状态={state}  名称={desc}")
        print(f"   驱动={drv}")
