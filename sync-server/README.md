# SallosIME 自部署同步服务

这个 Rust 服务用 Axum 提供 HTTP 接口，SQLite 保存账户和每个账户的最新加密快照。适合个人或小团队单实例部署。Windows 上的输入服务负责加密、解密和合并，Docker 主机只需运行此目录中的服务。

## 首次启动

在已安装 Docker Compose 的主机上进入 `sync-server` 目录。以下命令临时开放注册，宿主机仅在 `127.0.0.1:8787` 提供 HTTP。建议在接入公网反向代理前完成注册，远程主机可通过 SSH 本地端口转发访问。

**Linux 或 macOS 终端**

```sh
SALLOS_ALLOW_REGISTRATION=true docker compose up -d --build
docker compose ps
curl -fsS http://127.0.0.1:8787/healthz
```

**Windows PowerShell**

```powershell
$env:SALLOS_ALLOW_REGISTRATION = 'true'
docker compose up -d --build
docker compose ps
Invoke-RestMethod http://127.0.0.1:8787/healthz
```

健康检查返回 `ok` 后，在桌面端进入「账户同步」，填写服务根地址 `http://127.0.0.1:8787`，选择「注册并同步」。用户名支持 3 至 64 位英文字母、数字及 `._-`，统一转换为小写。密码长度为 12 至 256 个 UTF-8 字节。请为每个实例设置专属强密码并妥善保管，遗失后需依靠本机备份恢复资料。

**注册完成后立即关闭注册**。开放期间任何可访问服务的人都能创建账户。以下命令更新容器环境并保留数据卷，已有账户可继续登录。

```sh
SALLOS_ALLOW_REGISTRATION=false docker compose up -d
```

**Windows PowerShell**

```powershell
$env:SALLOS_ALLOW_REGISTRATION = 'false'
docker compose up -d
```

## 跨设备连接

在 Docker 宿主机上配置 HTTPS 反向代理和受信任证书。例如，宿主机 Caddy 可使用以下配置，将示例域名改成自己的域名。

```caddyfile
sync.example.com {
    reverse_proxy 127.0.0.1:8787
}
```

其他设备在「账户同步」填写 `https://sync.example.com` 并选择「登录并同步」。客户端允许本机回环 HTTP，远程地址要求 HTTPS。地址直接指向服务根路径，客户端自行添加 `/v1/...`。反向代理应保留 `Authorization`、`If-Match` 和 `ETag`，允许 `HEAD`、`GET`、`POST`、`PUT` 及 32 MiB 请求体，关闭缓存、请求体记录和认证头记录。避免在登录或同步接口配置重定向。

## 数据与维护

- 容器以 UID/GID `10001:10001` 运行。命名卷 `sync-data` 挂载到 `/data`，数据库文件为 `/data/sync.sqlite3`。保持单实例独占该卷。常规更新运行 `docker compose up -d --build`，保留原 Compose 项目名和数据卷。执行 `docker compose down -v` 会删除数据卷。
- 备份时先运行 `docker compose stop sync`，再用 `docker compose cp sync:/data/. ./sync-backup` 将整个目录复制到安全的空目录，随后运行 `docker compose start sync`。将备份移至受保护的独立存储。恢复前先停服并保存当前卷，整卷恢复至同一位置，确保 UID 10001 可读写。备份包含当时的会话记录和版本号，恢复后请重新核对登录状态及各设备的本地备份。
- 服务端存储用户名、Argon2id 加盐认证哈希、会话令牌的 SHA-256 摘要与过期时间、快照版本和密文。客户端先从密码派生独立的认证值与加密密钥，再用 AES-256-GCM 加密快照。服务端能看到账号、版本、大小和请求时间。每个账户保留一个最新版本，建议定期私下备份。
- 登录和注册合计每个用户名每分钟最多 8 次，整个实例每分钟最多 30 次，最多同时处理两次密码哈希和两次上传。遇到 `429` 请稍后重试。每次登录签发一个 90 天有效的随机会话令牌，退出登录时撤销当前令牌。
- 环境变量 `SALLOS_ALLOW_REGISTRATION` 默认为 `false`。`SALLOS_BIND` 和 `SALLOS_DB_PATH` 在镜像中分别为 `0.0.0.0:8787` 和 `/data/sync.sqlite3`，在本地调试进程中默认为 `127.0.0.1:8787` 和工作目录下的 `sync.sqlite3`。

## HTTP 接口

除健康检查、注册、登录外，其余请求都需 `Authorization: Bearer <token>`。认证失败返回 `401`。请通过桌面端创建账号，直接提交原始密码会与客户端派生的认证值产生差异。

| 请求 | 结果 |
| --- | --- |
| `GET /healthz` | `200`，正文 `ok` |
| `POST /v1/register`、`POST /v1/login` | JSON 字段 `username`、`password`（派生认证值），成功 `200`，返回 JSON 字段 `token`。注册关闭返回 `403`，名称占用返回 `409` |
| `POST /v1/logout` | `204` |
| `HEAD /v1/snapshot` | `200`，`ETag` 为带引号的十进制版本，初始为 `"0"` |
| `GET /v1/snapshot` | 返回当前 `ETag` 和密文，空账户返回 `204` |
| `PUT /v1/snapshot` | 请求体为 1 字节至 32 MiB 的 `application/octet-stream`，`If-Match` 为当前版本。原子写入成功返回 `204` 和递增 1 的新 `ETag`。缺少前提条件返回 `428`，版本冲突返回 `412`，超限返回 `413` |
