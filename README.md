<p align="center"><strong>cli-picker</strong></p>

<p align="center">在终端搜索、整理和启动本机 CLI。</p>

<p align="center">
  <a href="https://www.rust-lang.org/"><img src="https://img.shields.io/badge/Rust-2024%20Edition-000000" alt="Rust 2024 Edition"></a>
  <a href="https://github.com/zhouycheng/cli-picker/blob/main/LICENSE"><img src="https://img.shields.io/badge/license-MIT-blue.svg" alt="MIT License"></a>
  <br>
  <a href="#功能">功能</a> · <a href="#安装">安装</a> · <a href="#使用">使用</a> · <a href="#配置">配置</a> · <a href="#本地开发">本地开发</a>
</p>

cli-picker 扫描常见命令目录，在可搜索的终端列表中展示工具和路径。选中命令后直接启动。可切换分组、隐藏命令或查看使用次数。

## 功能

- 从 PATH、用户命令目录、Cargo 和 Homebrew 扫描可执行文件，并支持自定义扫描目录。
- 用分组、屏蔽名单和只显示名单整理工具，一个 CLI 可以加入多个分组。
- 按可执行文件路径记录经 cli-picker 启动的次数。
- 将命令交给当前终端运行，支持参数透传。
- 用 SQLite 在本机保存筛选规则、分组和使用次数。

## 安装

需要 Rust 工具链和 fzf。macOS 可通过 Homebrew 安装 fzf：

```sh
brew install fzf
```

通过 Cargo 直接从 GitHub 安装：

```sh
cargo install --git https://github.com/zhouycheng/cli-picker --locked
```

安装后启动交互列表：

```sh
cli-picker
```

## 使用

直接打开 AI 分组，分组名称不区分大小写：

```sh
cli-picker AI
cli-picker ai
```

将参数传递给所选工具：

```sh
cli-picker ai -- --version
```

交互快捷键：

| 快捷键 | 操作 |
| --- | --- |
| Enter | 启动选中命令 |
| Esc | 退出或返回 |
| Ctrl-G | 切换分组 |
| Ctrl-A | 将命令加入已有分组或新建分组 |
| Ctrl-D | 从当前分组移除命令 |
| Ctrl-X | 屏蔽命令 |

查看可见命令、分组清单和启动次数：

```sh
cli-picker list
cli-picker list ffmpeg
cli-picker list --group AI
cli-picker stats
cli-picker stats --group AI
cli-picker rules
```

管理屏蔽名单、只显示名单和分组：

```sh
cli-picker hide curl wget
cli-picker unhide curl
cli-picker only git gh codex
cli-picker only

cli-picker group add AI codex kimi
cli-picker group add 开发 git cargo
cli-picker group remove 开发 cargo
```

## 配置

扫描来源文件位于 XDG_CONFIG_HOME/cli-picker/sources，未设置 XDG_CONFIG_HOME 时使用 HOME/.config/cli-picker/sources。每行一个来源，按出现顺序扫描。创建该文件后，文件内容会替换内置默认列表。

内置默认来源：

```text
path
user
cargo
homebrew
```

还可以添加 go、pnpm、绝对目录或 ~/ 开头的用户目录。以 # 开头的行作为注释。

```text
path
user
cargo
homebrew
go
~/Developer/bin
/opt/custom-tools/bin
```

用户配置和使用记录保存在 XDG_STATE_HOME/cli-picker/，未设置 XDG_STATE_HOME 时使用 HOME/.local/state/cli-picker/。

## 本地开发

```sh
cargo build
cargo run
```

查看完整命令说明：

```sh
cli-picker --help
```

## 验证

```sh
cargo fmt --check
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
cargo build --locked --release
```

## 许可证

[MIT](LICENSE)
