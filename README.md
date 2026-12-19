# Clash Dash

Clash Dash 是一个面向 Mihomo（Clash Meta）的 TUI 管理项目，Web 管理端规划在后续阶段实现。

项目目标是使用 Rust 提供统一的本地或远程管理服务，支持代理节点、路由组、订阅、规则、连接、日志、系统代理和 TUN 等能力。产品设计参考 BOWel 的核心使用体验，但实现保持独立，并优先采用可复用的 Mihomo External Controller 能力。

## 当前状态

项目处于需求拆解与架构设计阶段。

开发计划见 [docs/DEVELOPMENT_PLAN.md](docs/DEVELOPMENT_PLAN.md)。

## 预期目录

- `server` Rust 管理服务与 Mihomo 适配层
- `web` React Web 管理界面
- `tui` 终端管理界面
- `shared` API 类型、配置模型与测试夹具
- `docs` 产品和工程文档
