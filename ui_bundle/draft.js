/** 每个面板独立追踪宿主草稿。编辑可被替换，只有宿主忙时才锁定操作。 */
window.connectDraft = function (refresh) {
  let scope, latest, cancelId, view, state = {}
  let readOnly = true
  const actions = window.AtpActions.connect({
    onState(next) {
      if (readOnly) return
      state = next
      // 快速改选时，只为最后一次点选匹配的草稿请求焦点。
      if (latest && !latest.token && !next.busy) {
        if (next.action_type !== latest.type || !next.draft_id ||
            !Object.entries(latest.payload).every(([k, v]) => next.payload?.[k] === v)) return
        latest.token = next.draft_id
        if (latest.cancel) {
          cancelId = actions.cancel()
          return
        }
        if (next.ready) actions.confirm() // 仅聚焦宿主按钮，仍由玩家确认。
      }
      if (!next.action_type) {
        latest = undefined
        // 本面板切换手牌或方向时，保留刚选好的新牌和朝向。
        if (cancelId) {
          cancelId = undefined
          return
        }
      }
      refresh(state, '')
    },
    onResult(result) {
      if (result.request_id === cancelId) {
        if (!result.ok) {
          cancelId = undefined
          refresh(state, result.error || '请在底部取消原行动')
        }
        return
      }
      if (result.request_id !== latest?.id) return
      latest = undefined
      if (!result.ok && !['已取消', '草稿已替换', '当前行动已失效'].includes(result.error)) {
        refresh(state, result.error || '请检查行动浮条')
      }
    },
  })
  window.addEventListener('message', ({ source, data }) => {
    if (source !== parent || data?.type !== 'view_sync' || !data.view) return
    view = data.view
    readOnly = data.read_only !== false
    const key = JSON.stringify([view.room_id, view.viewer_id, view.phase_seq, view.phase, readOnly])
    if (scope !== key) {
      scope = key
      latest = undefined
      cancelId = undefined
      state = {}
    }
  })
  return {
    get busy() { return !!state.busy },
    get state() { return state },
    get owned() { return !!latest && (!latest.token || latest.token === state.draft_id) },
    cancel() {
      if (!latest || readOnly || state.busy || cancelId) return
      if (!latest.token) latest.cancel = true
      else if (latest.token === state.draft_id) cancelId = actions.cancel()
    },
    update(type, payload) {
      const offer = view?.allowed_actions.find(a => a.action_type === type)
      if (readOnly || state.busy || !offer || offer.payload_schema?.['x-channel']) return
      const id = actions.update(type, payload)
      if (id) {
        latest = { id, type, payload }
        cancelId = undefined
      }
      return id
    },
  }
}

