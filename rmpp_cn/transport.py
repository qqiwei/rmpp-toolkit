"""The rmpp-sh boundary: host discovery, remote commands and rsync pushes.

Everything that talks to the tablet goes through this module, so the rest of
the tool never builds an ssh command line or handles a password.

rmpp-sh (https://github.com/qqiwei/rmpp-toolkit) is the only dependency:
`--scan` discovers the tablet, `--host` pins an address, `--sh` runs a command
and `--push` copies a file with rsync.  Its password handling (SSH_RM_PASS or
~/.config/rmpp/ssh.pass) is used unchanged.
"""

from __future__ import annotations

import os
import posixpath
import subprocess

from .common import DEFAULT_RMPP_SH, USB_HOST, RmppCnError, q


class Transport:
    def __init__(self, binary: str = DEFAULT_RMPP_SH, host: str = "",
                 password: str | None = None):
        self.binary = binary
        self.host = host
        self.password = password

    # -- plumbing --------------------------------------------------------- #

    def _env(self) -> dict[str, str]:
        # The host is passed as --host, not through the environment: newer
        # rmpp-sh releases dropped SSH_RM_HOST/SSH_RM_USER/SSH_RM_PORT.
        env = os.environ.copy()
        if self.password:
            env["SSH_RM_PASS"] = self.password
        return env

    def _argv(self, *action: str) -> list[str]:
        argv = [self.binary]
        if self.host:
            argv += ["--host", self.host]
        argv += list(action)
        return argv

    def _run(self, *action: str, data: bytes | None = None,
             check: bool = True, label: str = "rmpp-sh") -> subprocess.CompletedProcess:
        try:
            proc = subprocess.run(
                self._argv(*action),
                input=data,
                stdout=subprocess.PIPE,
                stderr=subprocess.PIPE,
                env=self._env(),
            )
        except FileNotFoundError:
            raise RmppCnError(
                f"找不到 {self.binary!r}；请先安装 rmpp-sh：\n"
                "  cargo install --git git@github.com:qqiwei/rmpp-toolkit.git\n"
                "或用 --rmpp-sh 指定它的路径"
            )
        if proc.returncode == 255:
            message = proc.stderr.decode(errors="replace").strip()
            raise RmppCnError(f"连接平板失败：{message or 'ssh 退出码 255'}")
        if check and proc.returncode != 0:
            tail = proc.stderr.decode(errors="replace").strip().splitlines()[-4:]
            raise RmppCnError(f"{label} 失败（退出码 {proc.returncode}）：" + " | ".join(tail))
        return proc

    # -- actions ---------------------------------------------------------- #

    def sh(self, script: str, *, check: bool = True, label: str = "远程命令") -> str:
        """Run a shell script on the tablet (`--sh 'sh -s'`, stdin)."""
        proc = self._run("--sh", "sh -s", data=script.encode(),
                         check=check, label=label)
        return proc.stdout.decode(errors="replace")

    def run(self, command: str, *, check: bool = True, label: str = "远程命令") -> str:
        """Run a single command line on the tablet."""
        proc = self._run("--sh", command, check=check, label=label)
        return proc.stdout.decode(errors="replace")

    def push(self, local, remote: str, *, dry_run: bool = False) -> None:
        """rsync a local file/dir to a remote path."""
        if dry_run:
            from .ui import info
            info(f"将推送 {local} -> {remote}")
            return
        self._run("--push", str(local), remote, label=f"推送 {local}")

    def put(self, path: str, data: bytes, *, dry_run: bool = False) -> None:
        """Write small generated files (demo metadata) without rsync."""
        if dry_run:
            from .ui import info
            info(f"将写入 {path}（{len(data)} 字节）")
            return
        self.sh(f"mkdir -p {q(posixpath.dirname(path))}", label="mkdir")
        self._run("--sh", f"cat > {q(path)}", data=data, label=f"写入 {path}")

    def read(self, path: str) -> str | None:
        proc = self._run(
            "--sh",
            f"if [ -f {q(path)} ]; then cat {q(path)}; else exit 3; fi",
            check=False,
        )
        return None if proc.returncode != 0 else proc.stdout.decode(errors="replace")

    def exists(self, path: str) -> bool:
        return self._run("--sh", f"test -e {q(path)}", check=False).returncode == 0


def resolve_host(binary: str = DEFAULT_RMPP_SH, host: str | None = None) -> tuple[str, str]:
    """Return (host, source); without a host, ask rmpp-sh --scan."""
    if host:
        return host, "--host"
    env_host = os.environ.get("SSH_RM_HOST")
    if env_host:
        return env_host, "SSH_RM_HOST"
    try:
        proc = subprocess.run(
            [binary, "--scan"],
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            timeout=45,
        )
    except FileNotFoundError:
        raise RmppCnError(
            f"找不到 {binary!r}；请先安装 rmpp-sh：\n"
            "  cargo install --git git@github.com:qqiwei/rmpp-toolkit.git"
        )
    except subprocess.TimeoutExpired:
        raise RmppCnError("rmpp-sh --scan 超时；请按电源键唤醒平板，或用 --host 指定地址")
    hosts = []
    for line in proc.stdout.decode(errors="replace").splitlines():
        # Columns: address, secure-boot gate ("unlocked" on a Paper Pro), banner.
        parts = line.split()
        if len(parts) >= 2 and parts[1] == "unlocked":
            hosts.append(parts[0])
    if not hosts:
        raise RmppCnError(
            "没有找到平板（rmpp-sh --scan 无结果）。请按电源键唤醒设备，"
            "或用 --host / SSH_RM_HOST 指定地址"
        )
    return (USB_HOST if USB_HOST in hosts else hosts[0]), "rmpp-sh --scan"
