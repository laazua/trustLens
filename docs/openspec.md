# trustLens OpenSpec 工作规范

## 1. 文档目的

本文定义 trustLens 使用 OpenSpec 管理需求、系统规范和工程变更的工作方式。

OpenSpec 是项目管理已确认系统行为和需求变更的核心机制。

所有 AI 辅助开发和人工开发均应遵循本文件。

> 当前状态：`docs/openspec/specs/` 尚无已批准 spec，`docs/openspec/changes/` 尚无进行中 change。首个实现前必须先建立 MVP spec/change。

## 2. OpenSpec 目录结构

OpenSpec 统一放置在 `docs/openspec/`。

```text
docs/
└── openspec/
    ├── config.yaml
    ├── specs/
    │   ├── privacy-baseline/
    │   ├── session-isolation/
    │   ├── traffic-protection/
    │   └── dns-protection/
    └── changes/
        ├── archive/
        └── <change-id>/
```

说明：

- `config.yaml`：OpenSpec 项目配置。
- `specs/`：当前已确认的系统规范。
- `changes/`：正在提议、设计、实现或验证的变更。
- `changes/archive/`：已完成并归档的变更。

以上 spec 目录是建议的能力划分，只有实际创建并经过确认的规范才构成项目事实。

禁止在项目根目录另建第二套 `openspec/`。

## 3. OpenSpec 的职责

OpenSpec 主要负责：

- 定义系统能力；
- 定义用户可观察行为；
- 定义业务规则；
- 定义网络处理行为；
- 定义安全和隐私约束；
- 记录系统行为变化；
- 管理需求变更生命周期；
- 为测试和验收提供依据。

专业文档负责通用工程规范。

OpenSpec 负责具体系统行为。

两者不能相互替代。

## 4. 什么时候必须创建 Change

以下情况必须创建 OpenSpec Change：

### 4.1 产品功能

- 新增用户可见功能；
- 修改现有功能；
- 删除已有能力；
- 修改功能边界。

### 4.2 网络行为

- 修改流量接入方式；
- 修改 HTTP CONNECT 或 SOCKS5 行为；
- 修改 DNS 处理；
- 修改隧道行为；
- 修改路由或出口策略；
- 修改 IPv4/IPv6 处理。

### 4.3 身份与会话

- 修改身份模型；
- 修改用户或租户隔离；
- 修改会话生命周期；
- 修改认证和授权；
- 修改缓存或连接池隔离。

### 4.4 安全与隐私

- 修改日志字段；
- 修改数据保留；
- 修改敏感信息处理；
- 修改加密传输；
- 修改系统权限；
- 修改安全默认值。

### 4.5 配置和接口

- 新增配置项；
- 删除配置项；
- 修改配置默认值；
- 修改配置兼容性；
- 修改管理 API；
- 修改错误语义。

纯格式化、拼写修正和不改变系统行为的注释调整，通常不需要创建 Change。

## 5. Change 生命周期

建议遵循以下流程：

### 阶段一：需求确认

明确：

- 当前问题；
- 用户需求；
- 目标行为；
- 非目标；
- 约束；
- 验收条件。

### 阶段二：创建 Change

在：

```text
docs/openspec/changes/<change-id>/
```

创建对应变更工件。

Change ID 使用简洁的 kebab-case。

例如：

```text
add-session-isolation
add-dns-protection
add-tunnel-fail-closed
```

### 阶段三：设计审查

重点审查：

- 架构影响；
- 安全影响；
- 隐私影响；
- 网络行为；
- 兼容性；
- 资源消耗；
- 故障行为；
- 测试方案。

涉及安全边界和产品承诺的决策必须由负责人确认。

### 阶段四：任务拆分

将变更拆分为可执行任务。

任务应明确：

- 修改模块；
- 修改文件；
- 依赖条件；
- 测试要求；
- 验收标准。

### 阶段五：实现

获得批准后开始实现。

实现必须遵循：

- `AGENTS.md`；
- `docs/architecture.md`；
- `docs/development.md`；
- 相关 standards；
- 相关 security 文档；
- 已批准的 OpenSpec Change。

### 阶段六：验证

执行：

- 单元测试；
- 集成测试；
- 必要的安全测试；
- 隐私测试；
- OpenSpec 校验；
- CI 检查。

### 阶段七：归档

变更完成并通过验收后：

- 更新正式 specs；
- 将 Change 归档；
- 确保文档与实现一致；
- 保留必要的变更历史。

## 6. Spec 编写规范

Spec 必须描述明确、可观察、可验证的系统行为。

每个能力规范应尽可能包含：

1. 能力目标；
2. 适用范围；
3. 正常行为；
4. 异常行为；
5. 安全约束；
6. 隐私约束；
7. 验收场景。

验收场景应具有明确的前置条件、操作和预期结果。

避免使用没有量化定义的模糊措辞。

例如，不应只写：

```text
系统应安全地处理网络请求。
```

应描述具体行为：

```text
当请求未通过访问授权时，系统必须拒绝建立上游连接。
```

## 7. 规范与实现的一致性

实现必须符合已批准的 OpenSpec。

如果实现发现规范存在问题：

1. 暂停相关行为变更；
2. 说明发现的问题；
3. 提出规范修改建议；
4. 创建或更新 Change；
5. 获得批准后继续实现。

不得为了让当前实现通过测试而擅自修改规范含义。

## 8. 冲突处理

出现文档冲突时：

- OpenSpec spec 决定已确认的系统行为；
- 本文件定义 OpenSpec 工作流程；
- 专业文档定义通用工程规则；
- `AGENTS.md` 定义 AI 工作入口和项目级约束；
- README 仅作为项目介绍。

若冲突涉及安全、隐私或流量保护，必须暂停并请求负责人确认。

## 9. OpenSpec 工具使用

必须使用仓库当前安装版本支持的 OpenSpec CLI。

开始操作前检查：

```bash
openspec --version
openspec --help
```

根据实际版本和帮助信息执行对应的校验、展示和归档命令。

不得假设所有版本都支持相同参数。

不得伪造 OpenSpec 校验结果。

## 10. Change 完成条件

一个 Change 只有在以下条件满足后才能归档：

- 需求已确认；
- 变更工件完整；
- 实现已完成；
- 测试已完成；
- 安全影响已审查；
- 隐私影响已审查；
- 相关 specs 已更新；
- OpenSpec 校验通过；
- 已知风险已记录。

如果仍有未完成任务或未解决的安全问题，不得将其描述为完整交付。

## 11. 与 AI 开发协作

AI 开始任何任务前必须：

1. 读取根目录 `AGENTS.md`。
2. 读取本文件。
3. 读取任务相关的专业文档。
4. 读取相关 specs。
5. 检查相关 Change。
6. 确认当前任务是否需要创建 Change。

AI 不得：

- 假设不存在的 spec 已经建立；
- 假设未批准的 Change 已经获得批准；
- 仅凭 README 实现安全关键行为；
- 自行改变隐私承诺；
- 自行放宽 Fail Closed 约束；
- 虚报 OpenSpec 校验结果。

## 12. 相关文档

- `AGENTS.md`
- `docs/architecture.md`
- `docs/development.md`
- `docs/standards/rust.md`
- `docs/standards/network.md`
- `docs/standards/api.md`
- `docs/standards/configuration.md`
- `docs/security/security.md`
- `docs/security/privacy.md`
- `docs/testing/testing.md`
- `docs/deployment/deployment.md`