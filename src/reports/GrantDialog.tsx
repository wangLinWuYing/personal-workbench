import { useState } from 'react'
import { ShieldCheck } from 'lucide-react'
import { Modal } from '../desk/Assets'
import {
  basic,
  fields,
  sensitive,
  providers,
  send,
  type Service,
  type Grant,
} from './model'
const explain: Record<Service, string> = {
  local: '在本机统计数量、摘录短句，不使用模型，不产生 API 费用。',
  deepseek:
    '云端推理 · api.deepseek.com · 按 API 用量计费。授权后，生成时会将预览资料发送至该服务。',
  codex:
    '官方工具 · 使用 CLI 账号及其额度。尚未验证全局指令、记忆和工具访问的隔离，自动汇总已暂停。',
}
export function GrantDialog({
  name,
  project,
  current,
  close,
  refresh,
}: {
  name: string
  project: string
  current?: Grant
  close: () => void
  refresh: () => Promise<void>
}) {
  const [g, set] = useState<Grant>(
    current ?? {
      project,
      localOnly: true,
      service: 'local',
      model: '',
      fields: basic,
    },
  )
  const [busy, working] = useState(false),
    [error, warn] = useState(''),
    [tip, tell] = useState('')
  function change(service: Service, localOnly = g.localOnly) {
    set({
      project,
      service,
      localOnly,
      model: service === 'deepseek' ? 'deepseek-flash' : '',
      fields: basic,
    })
  }
  async function update(action: 'grant' | 'revoke' | 'key', remove = false) {
    working(true)
    warn('')
    try {
      if (action === 'key') {
        const ok = await send<boolean>('key', { remove })
        if (ok) {
          tell(remove ? '已移除密钥' : '密钥已保存，请重新确认授权')
          await refresh()
        }
      } else {
        await send(action, action === 'grant' ? { grant: g } : { project })
        await refresh()
        close()
      }
    } catch (e) {
      warn(String(e))
    } finally {
      working(false)
    }
  }
  function options(keys: string[]) {
    return (
      <div className="rp-fields">
        {keys.map((key) => (
          <label key={key}>
            <input
              type="checkbox"
              disabled={key === 'image' && g.model !== 'deepseek-flash'}
              checked={g.fields.includes(key)}
              onChange={(e) =>
                set({
                  ...g,
                  fields: e.target.checked
                    ? [...g.fields, key]
                    : g.fields.filter((x) => x !== key),
                })
              }
            />
            {fields[key]}
          </label>
        ))}
      </div>
    )
  }
  return (
    <Modal
      title={name + ' · 项目授权'}
      close={() => {
        if (!busy) close()
      }}
      style="rp-dialog"
    >
      <div className="sheet-body rp-stack">
        <label className="rp-row">
          <input
            type="checkbox"
            checked={g.localOnly}
            onChange={(e) =>
              change(e.target.checked ? 'local' : g.service, e.target.checked)
            }
          />
          仅允许本机处理
        </label>
        <div className="segmented">
          {(Object.keys(providers) as Service[])
            .filter((x) => !g.localOnly || x === 'local')
            .map((x) => (
              <button
                key={x}
                aria-pressed={g.service === x}
                onClick={() => {
                  if (g.service !== x) change(x)
                }}
              >
                {providers[x]}
              </button>
            ))}
        </div>
        <p className="rp-help">{explain[g.service]}</p>
        {g.service === 'deepseek' && (
          <>
            <div className="rp-row">
              <select
                className="rp-input grow"
                aria-label="云端模型"
                value={g.model}
                onChange={(e) =>
                  set({
                    ...g,
                    model: e.target.value,
                    fields: g.fields.filter((f) => f !== 'image'),
                  })
                }
              >
                <option>deepseek-flash</option>
                <option>deepseek-v4-pro</option>
              </select>
              <button disabled={busy} onClick={() => update('key')}>
                保存密钥
              </button>
              <button disabled={busy} onClick={() => update('key', true)}>
                移除密钥
              </button>
            </div>
            <small>{tip || '密钥由 macOS 钥匙串管理，全局共用。'}</small>
          </>
        )}
        <b>基础资料</b>
        {options(basic)}
        <b>敏感资料 · 按次补充</b>
        {options(sensitive)}
        <small>
          仅使用本次手动粘贴或选择的资料。图片仅限 DeepSeek
          Flash，确认后发送所选原图。摘要可能包含这些资料中的信息。
        </small>
        <p className="rp-help">
          每个项目同时启用一个服务。保存将替换原授权，直到撤销或更换主目录。保存时不会发送资料。
        </p>
      </div>
      {error && <div className="inline-error">{error}</div>}
      <div className="sheet-actions">
        {current && (
          <button
            disabled={busy}
            className="danger"
            onClick={() => update('revoke')}
          >
            撤销授权
          </button>
        )}
        <span className="grow" />
        <button onClick={close} disabled={busy}>
          取消
        </button>
        <button
          className="primary"
          disabled={busy || !g.fields.length || g.service === 'codex'}
          onClick={() => update('grant')}
        >
          <ShieldCheck size={15} />
          确认授权
        </button>
      </div>
    </Modal>
  )
}
