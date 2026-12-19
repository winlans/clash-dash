# Clash Dash

Clash Dash 是一个面向 Mihomo（Clash Meta）的 TUI 管理项目，Web 管理端规划在后续阶段实现。

项目目标是使用 Rust 提供统一的本地或远程管理服务，支持代理节点、路由组、订阅、规则、连接、日志、系统代理和 TUN 等能力。产品设计参考 BOWel 的核心使用体验，但实现保持独立，并优先采用可复用的 Mihomo External Controller 能力。

## 当前状态

项目处于需求拆解与架构设计阶段。

开发计划见 [docs/DEVELOPMENT_PLAN.md](docs/DEVELOPMENT_PLAN.md)。

## 运行 TUI

发布版本支持一条命令安装 Linux 和 macOS。将 `OWNER/REPO` 替换成项目的 GitHub 仓库地址：

```bash
curl -fsSL https://raw.githubusercontent.com/OWNER/REPO/main/install.sh | CLASH_DASH_REPO=OWNER/REPO sh
```

安装器会下载 Clash Dash 和匹配架构的 Mihomo，创建默认配置。Linux 上会自动创建并启用用户级 systemd 服务。订阅配置可以在安装前通过发布包配置注入，或由后续 TUI 操作添加。

默认连接 `http://127.0.0.1:9090`，本地数据保存在 `data/clash-dash.db`。

```bash
cargo run -p clash-dash
```

Linux 也支持 Mihomo 的 Unix Socket 控制器。

```bash
CLASH_DASH_CONTROLLER_UNIX=/run/user/1000/mihomo.sock \
cargo run -p clash-dash
```

树莓派部署可以使用一条命令完成。脚本会自动读取本机 BOWel 的启用订阅 URL，生成树莓派配置，安装 Mihomo，构建 Clash Dash，创建并启用 systemd 服务：

```bash
scripts/deploy-raspi.sh
ssh raspi '~/.local/bin/clash-dash'
```

树莓派部署脚本会自动安装并启用用户级 systemd 服务 `mihomo.service` 和 `clash-dash.service`。服务文件位于 `deploy/`，不会要求 root 权限。

可以通过环境变量覆盖连接地址和数据目录。

```bash
CLASH_DASH_CONTROLLER=http://127.0.0.1:9090 \
CLASH_DASH_DATA_DIR=$HOME/.local/share/clash-dash \
cargo run -p clash-dash
```

发布包会携带匹配平台的 Mihomo 核心。Mihomo 作为独立进程运行，Clash Dash 负责启动和管理它。

Linux 构建包含 Mihomo 的发布包：

```bash
scripts/package-linux.sh
```

运行前需要准备配置：

```bash
mkdir -p ~/.config/clash-dash
cp config.example.yaml ~/.config/clash-dash/config.yaml
```

如果希望显式指定 Mihomo 核心和配置文件，也可以使用环境变量：

```bash
CLASH_DASH_MIHOMO_BIN=/path/to/mihomo \
CLASH_DASH_MIHOMO_CONFIG=/path/to/config.yaml \
cargo run -p clash-dash
```

Mihomo 使用 GPL-3.0 许可证，发布包需要同时携带其许可证和对应源码获取信息。Clash Dash 自身代码与 Mihomo 核心保持进程隔离。

TUI 操作支持页面切换、节点切换、代理模式切换、TUN 切换、系统代理接管、连接关闭、订阅记录删除和状态刷新。完整快捷键见 [docs/TASK_BREAKDOWN.md](docs/TASK_BREAKDOWN.md)。

系统代理接管使用当前平台的用户级设置。Linux 优先使用 GNOME `gsettings`，没有 GNOME 配置接口时使用 KDE `kwriteconfig6`。macOS 使用 `networksetup`，Windows 使用当前用户的 Internet Settings。Linux GNOME 接管前的设置会保存并在关闭接管时恢复。

## 预期目录

- `server` Rust 管理服务与 Mihomo 适配层
- `web` React Web 管理界面
- `tui` 终端管理界面
- `shared` API 类型、配置模型与测试夹具
- `docs` 产品和工程文档
