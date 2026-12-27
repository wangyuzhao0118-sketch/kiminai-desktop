# 基米奈独立版

需要一台已登录图形桌面的 Apple 芯片 Mac，系统提供 /usr/bin/screen，命令行工具提供 Python 3.9 或更新的版本。先在该 Mac 登录自己的 AGY CLI，Claude Code 可选。应用沿用这两款工具的本机账号，不收集登录口令。对话、自动整理和后台任务会使用相应账号的额度。

首次打开桌面版，在「服务与配对」中选择本机或填好 SSH 别名的远程 Mac。点「安装或更新」，完成后点「连接这台 Mac」。远程和手机需要两端在同一 Tailscale 网络，开启对应开关。在 Android 应用里输入这里生成的地址和配对码。每个码有效 10 分钟，仅一次。远程已有服务时，可以只填地址和配对码，无需 SSH。

也可在此目录运行 /usr/bin/python3 -B setup.py install，默认只监听本机。加 --network 可监听本机及 Tailscale。再次运行安装命令可升级。检查和管理可用 status、pair、start、stop、uninstall。AGY 的默认模型用 --model neon 或 helium，Claude 可用 --claude sonnet、opus 或 haiku。更新请使用完整新包，保持原来的网络设置。服务随用户登录启动。

工作区在 ~/KiminaiWorkspace 和 ~/KiminaiWorkspace-Claude，运行数据在 ~/Library/Application Support/KiminaiCore。卸载停止后台、移除登录项和程序版本，保留本地数据、设备授权和原有工作区。手动改过的规则不会被更新覆盖。模型工具的原始历史由各自的 CLI 保管。

独立版不含私人账号、语音样本、Teams、游戏服务器或浏览器控制插件。数学和代码卡、历史、任务、提醒、共用记忆以及两位助理分别的对话均由本机服务处理。朗读通过 macOS 系统语音完成。
