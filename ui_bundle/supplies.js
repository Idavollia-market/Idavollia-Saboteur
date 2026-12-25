/** 矿图内的补给浮层。公开牌堆和状态，选牌范围与草稿由矿图的宿主连接提供。 */
window.createSupplies = function (panel, preempt, clearSelection) {
  'use strict'
  const { art, node, seatBadges, choices, handCards } = window.MinePanel
  const el = id => document.getElementById(id)
  const dialog = el('supplies'), open = el('open-supplies')
  const confirm = el('confirm'), hand = el('supply-hand'), operations = el('operations')
  const isSupply = type => type === 'discard' || type?.startsWith('remove_')
  const offers = () => panel.external ? [] : panel.actions().filter(a => isSupply(a.action_type))
  let view, actionId = '', slots = []

  function showStatus() {
    const state = view.public_state
    el('supply-draw').textContent = state.draw
    el('supply-discard').textContent = state.discard
    const conditions = el('conditions')
    conditions.replaceChildren()
    state.seats.forEach((seat, index) => {
      const badges = seatBadges(seat)
      if (!badges.length) return
      const row = node('div', undefined, 'condition')
      row.append(node('strong', view.players[index].display_name))
      for (const badge of badges) row.append(node('span', badge))
      conditions.append(row)
    })
    if (!conditions.childElementCount) {
      conditions.append(node('span', '场上暂无状态牌', 'clear-status'))
    }
  }

  function nextSelection(slot) {
    if (slots.includes(slot)) return slots.filter(value => value !== slot)
    return [...slots, slot].sort((a, b) => a - b)
  }

  // 只允许逐步选出宿主列出的组合。原位更新手牌，保留焦点和窄屏滚动位置。
  function updateSelection(active) {
    const entries = choices(active)
    const combinations = entries.map(entry => entry.const.split(',').map(Number))
    Array.from(hand.children).forEach((button, index) => {
      const slot = index + 1
      const selected = slots.includes(slot)
      const next = nextSelection(slot)
      button.setAttribute('aria-pressed', String(selected))
      button.disabled = !selected && !combinations.some(set => next.every(value => set.includes(value)))
    })
    const sizes = combinations.map(set => set.length)
    const min = Math.min(...sizes), max = Math.max(...sizes)
    const range = min === max ? min : min + '–' + max
    el('selection').textContent = slots.length
      ? '已选 ' + slots.length + ' 张' + (slots.length < min ? '，还需 ' + (min - slots.length) + ' 张' : '')
      : '请选择 ' + range + ' 张手牌'
    confirm.disabled = !entries.some(entry => entry.const === slots.join(','))
    confirm.hidden = min === max
    if (confirm.hidden) el('selection').textContent += '，选满后到底部确认'
  }

  function render() {
    showStatus()
    const available = offers()
    const active = available.find(a => a.action_type === actionId) || available[0]
    operations.replaceChildren()
    hand.replaceChildren()
    el('exchange').hidden = !active
    if (!active) return
    if (actionId !== active.action_type) {
      actionId = active.action_type
      slots = []
    }
    if (available.length === 1) operations.append(node('strong', active.label))
    else for (const offer of available) {
      const button = node('button', offer.label)
      button.type = 'button'
      button.setAttribute('aria-pressed', String(offer === active))
      button.addEventListener('click', () => {
        if (actionId === offer.action_type) return
        actionId = offer.action_type
        slots = []
        render()
        operations.querySelector('[aria-pressed="true"]').focus()
      })
      operations.append(button)
    }
    handCards(view).forEach((card, index) => {
      const button = node('button', undefined, 'supply-card')
      button.type = 'button'
      button.title = card.detail || card.alt
      button.append(art(card.asset_id), node('span', card.alt))
      button.addEventListener('click', () => {
        slots = nextSelection(index + 1)
        updateSelection(active)
        if (confirm.hidden && !confirm.disabled) finishSelection()
      })
      hand.append(button)
    })
    updateSelection(active)
  }

  open.addEventListener('click', () => {
    preempt()
    if (!panel.external && offers().length) clearSelection()
    render()
    dialog.showModal()
    dialog.scrollTop = 0
  })
  el('close-supplies').addEventListener('click', () => dialog.close())
  dialog.addEventListener('click', event => {
    if (event.target !== dialog) return
    const box = dialog.getBoundingClientRect()
    if (event.clientX < box.left || event.clientX > box.right ||
        event.clientY < box.top || event.clientY > box.bottom) dialog.close()
  })
  function finishSelection() {
    const action = offers().find(a => a.action_type === actionId)
    if (!action) return
    dialog.close()
    panel.prepare(action, slots.join(','))
  }
  confirm.addEventListener('click', finishSelection)

  return {
    isSupply,
    reset() {
      dialog.close()
      hand.replaceChildren()
      operations.replaceChildren()
      actionId = ''
      slots = []
    },
    selectDraft(type, value) {
      const supply = isSupply(type)
      actionId = supply ? type : ''
      slots = supply && value ? value.split(',').map(Number) : []
    },
    sync(next) {
      view = next
      open.hidden = view.phase !== 'dig'
      if (open.hidden || panel.waiting) dialog.close()
      if (dialog.open) render()
    },
  }
}
