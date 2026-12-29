import { useEffect, useRef, useState } from 'react'
import { invoke } from '@tauri-apps/api/core'
import {
  Archive,
  CheckCircle2,
  History,
  ShieldCheck,
  Trash2,
} from 'lucide-react'
import { Card, Icon } from './ui'
import { Modal } from './desk/Assets'
import { size } from './desk/media'
import './backups.css'

type Item = {
  id: string
  kind: 'upgrade' | 'manual' | 'rollback'
  at: number
  bytes: number
}
type View = { items: Item[]; message: string | null; version: number }
type Choice = { type: 'restore' | 'delete'; item: Item }
const labels = {
  upgrade: '升级前备份',
  manual: '手动备份',
  rollback: '恢复前备份',
}
const stamp = (at: number) =>
  new Date(at * 1000).toLocaleString('zh-CN', { hour12: false })
export function Backups() {
  const [view, show] = useState<View>()
  const [busy, working] = useState('')
  const [choice, ask] = useState<Choice>()
  const [error, warn] = useState('')
  const [verified, verify] = useState('')
  const ticket = useRef(0)
  async function run(
    type: 'list' | 'create' | 'verify' | 'restore' | 'delete',
    id?: string,
  ) {
    const n = ++ticket.current
    working(type)
    warn('')
    try {
      const next = await invoke<View>('backups', { command: { type, id } })
      if (n !== ticket.current) return
      show(next)
      ask(undefined)
      if (type === 'verify') verify(id!)
    } catch (e) {
      if (n === ticket.current) warn(String(e))
    } finally {
      if (n === ticket.current) working('')
    }
  }
  useEffect(() => {
    void run('list')
  }, [])
  const restore = choice?.type === 'restore'
  return (
    <Card
      title="本机备份"
      style="backup-card"
      extra={
        <button
          className="primary"
          disabled={!!busy}
          onClick={() => run('create')}
        >
          <Archive size={15} />
          {busy === 'create' ? '正在备份…' : '立即备份'}
        </button>
      }
    >
      <p className="hint">
        备份项目设置、布局、素材索引、应用收藏、工作记忆和报告。仅存本机，保留 7
        天。
      </p>
      {view?.message && (
        <p role="status" className="backup-result">
          {view.message}
        </p>
      )}
      {error && !choice && (
        <p className="backup-error" role="alert">
          {error}
        </p>
      )}
      <div className="backup-list">
        {view?.items.map((item) => (
          <div className="row" key={item.id}>
            <Icon
              icon={item.kind === 'manual' ? Archive : History}
              tone="purple"
            />
            <div className="grow">
              <b>
                {labels[item.kind]} · {stamp(item.at)}
              </b>
              <small>
                {size(item.bytes)} · {stamp(item.at + 7 * 86400)} 到期
              </small>
            </div>
            <button
              className="link"
              disabled={!!busy}
              onClick={() => run('verify', item.id)}
            >
              {verified === item.id ? (
                <>
                  <CheckCircle2 size={14} />
                  已校验
                </>
              ) : (
                <>
                  <ShieldCheck size={14} />
                  校验
                </>
              )}
            </button>
            <button
              disabled={!!busy}
              onClick={() => {
                warn('')
                ask({ type: 'restore', item })
              }}
            >
              恢复
            </button>
            <button
              disabled={!!busy}
              className="square danger"
              aria-label={'删除' + labels[item.kind] + stamp(item.at)}
              onClick={() => {
                warn('')
                ask({ type: 'delete', item })
              }}
            >
              <Trash2 size={15} />
            </button>
          </div>
        ))}
      </div>
      {!view?.items.length && !error && (
        <p className="hint">
          {view
            ? '暂无备份。首次升级旧版项目库时会自动创建。'
            : '正在读取本机备份…'}
        </p>
      )}
      <details>
        <summary>备份范围和恢复方式</summary>
        <p>
          备份不含项目原件、活动日志、钥匙串密钥或授权。为遵守 90
          天保留期限，备份只收录最近 83
          天的自动记录，手动笔记和报告不限日期。备份未加密。
        </p>
        <p>
          恢复时工作台会退出，再次打开时替换项目库。工作台会先备份当前数据。恢复后需重新授权
          AI 和服务接管。备份和项目库位于同一磁盘。
        </p>
      </details>
      {choice && (
        <Modal
          title={restore ? '恢复本机备份' : '删除本机备份'}
          close={() => {
            if (!busy) {
              warn('')
              ask(undefined)
            }
          }}
          style="backup-confirm"
        >
          <div className="sheet-body">
            <b>
              {labels[choice.item.kind]} · {stamp(choice.item.at)}
            </b>
            {restore ? (
              <>
                <p>
                  确认后工作台将退出。下次打开时，会先备份当前项目库，再替换为这个版本。请先保存未完成的编辑。
                </p>
                <p>
                  磁盘上的项目文件保持不变。恢复后需重新授权 AI 和服务接管。
                </p>
              </>
            ) : (
              <p>此备份将被永久删除。当前项目库和源文件保持不变。</p>
            )}
          </div>
          {error && (
            <div role="alert" className="inline-error">
              {error}
            </div>
          )}
          <div className="sheet-actions">
            <span className="grow" />
            <button
              disabled={!!busy}
              onClick={() => {
                warn('')
                ask(undefined)
              }}
            >
              取消
            </button>
            <button
              className={restore ? 'primary' : 'destructive'}
              disabled={!!busy}
              onClick={() => run(choice.type, choice.item.id)}
            >
              {busy
                ? '正在处理…'
                : restore
                  ? '退出并在下次打开时恢复'
                  : '确认删除'}
            </button>
          </div>
        </Modal>
      )}
    </Card>
  )
}
