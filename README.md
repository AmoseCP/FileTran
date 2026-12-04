# FileTran · 局域网文件互传

Rust 桌面应用，支持 Windows、macOS 和 Linux。手机用相机扫码，在浏览器里与电脑双向传输文本和文件。界面默认简体中文，电脑和手机均可独立切换为 English。

## 使用方法

1. 打开电脑上的 FileTran，将手机和电脑连到同一 Wi-Fi。若系统询问是否允许网络访问，请允许访问受信任的本地网络。
2. 在手机上扫描二维码，打开连接页。有效期为 **60 秒**，点击 **刷新二维码** 会立即让旧码失效。已配对的手机可继续传输。
3. 电脑和手机均可通过 **选择文件** 发送。Windows、macOS 和 Linux X11 下，电脑也可拖入文件。在传输记录中可选中文字后复制，或点击「复制全文」。收到文件后可保存或下载。每个文件最大 **512 MiB**，文本消息最大 **32 KiB**（UTF-8）。
4. 多台手机可在同一个二维码的有效期内分别扫码。电脑在传输记录上方选择目标手机。

如果扫码后打不开，可在桌面左侧切换 **局域网地址** 并重新扫码。访客 Wi-Fi 的设备隔离功能可能阻止连接。传输使用局域网 HTTP，适合受信任的 Wi-Fi。文件在桌面应用运行期间暂存在电脑上，请及时保存需要保留的文件。关闭应用后会话结束。

## 下载与构建

从 [GitHub Releases](https://github.com/AmoseCP/FileTran/releases/latest) 下载对应系统的发行包。下方的 `dist/` 路径适用于本地构建。

- **macOS 12 或更高版本**：打开 `dist/FileTran-macOS.dmg`，将 `FileTran.app` 拖到「应用程序」文件夹。也可从 `dist/FileTran-macOS.zip` 解压安装。通用版本支持 Apple Silicon 与 Intel。公开包目前使用临时签名，尚未做 Apple 公证。如果 macOS 提示 Apple 无法检查恶意软件，请先确认文件来自本项目的 GitHub Releases，尝试打开后关闭提示。在「系统设置 → 隐私与安全性 → 安全性」选择 FileTran 旁的「仍要打开」，然后按提示确认。[Apple 支持](https://support.apple.com/en-us/102445)
- **Windows**：Intel / AMD 64 位电脑下载 `FileTran-Windows-x64.zip`。Windows 11 ARM64 电脑下载 `FileTran-Windows-ARM64.zip`。解压后打开 `FileTran.exe`。首次启动时，可按系统提示允许专用网络访问。

### Linux 安装

Linux 提供 x86_64（Intel / AMD）和 ARM64 两个版本。支持 Wayland 和 X11 图形会话。

| 系统 | 安装包 |
| --- | --- |
| Ubuntu、Debian 和 Linux Mint | 安装 `dist/filetran_0.1.3_amd64.deb` 或 `dist/filetran_0.1.3_arm64.deb`，然后从应用菜单打开 FileTran。 |
| Fedora、Arch、openSUSE 等使用 glibc 的发行版 | 解压 `dist/FileTran-Linux-x86_64.tar.gz` 或 `dist/FileTran-Linux-aarch64.tar.gz`，在解压目录运行 `./filetran`。 |

APT 安装示例（ARM64 请换成对应的包）：

```sh
sudo apt install ./dist/filetran_0.1.3_amd64.deb
```

便携版以 glibc 2.31 为兼容基线，需要已有桌面环境和 OpenGL/EGL 运行库。文件选择和保存需要支持文件选择的桌面 Portal 或 Zenity。使用 musl 的 Alpine Linux 不适用该便携包。

### 从源代码构建

源代码需要 Rust stable。开发运行和测试：

```sh
cargo run --locked
cargo test --locked
```

macOS 通用包（需安装 Xcode 命令行工具）：

```sh
rustup target add aarch64-apple-darwin x86_64-apple-darwin
scripts/package-macos.sh universal
```

生成经 Apple 公证的包时，将 `FILETRAN_MACOS_SIGN_IDENTITY` 设为本机钥匙串中的 **Developer ID Application** 证书全名，将 `FILETRAN_MACOS_NOTARY_PROFILE` 设为通过 `xcrun notarytool store-credentials` 保存的配置名称，再运行同一打包脚本。脚本会提交应用和磁盘映像并附加公证票据。[Apple 公证文档](https://developer.apple.com/documentation/security/notarizing-macos-software-before-distribution/)

Windows（通过 Visual Studio 安装对应架构的 MSVC C++ 生成工具）：

```powershell
rustup target add x86_64-pc-windows-msvc aarch64-pc-windows-msvc
./scripts/package-windows.ps1 -Architecture x64
./scripts/package-windows.ps1 -Architecture ARM64
```

Linux 发布包（采用 Debian 11 构建环境）：

```sh
docker build --platform linux/amd64 -f scripts/linux.Dockerfile --output type=local,dest=dist .
docker build --platform linux/arm64 -f scripts/linux.Dockerfile --output type=local,dest=dist .
```

也可在 Linux 上运行 `scripts/package-linux.sh` 生成当前架构的发布包，需要 Cargo、GNU binutils 和 `dpkg-deb`。

内置字体为 [Noto Sans SC](https://github.com/notofonts/noto-cjk/tree/f8d157532fbfaeda587e826d4cd5b21a49186f7c/Sans)，使用 [SIL Open Font License](assets/NotoSansSC-OFL.txt)。
