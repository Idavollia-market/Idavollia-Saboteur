/**
 * 矿井补给。展示公开的牌堆与状态牌，只有行动席可以用本人手牌暗弃换牌或解除状态。
 */
(() => {
  'use strict'
  const { art, node, seatBadges, choices, handCards, observeSize, connect } = window.MinePanel
  const el = id => document.getElementById(id)
  const confirm = el('confirm'), hand = el('hand'), operations = el('operations')
  const reportSize = observeSize(el('supplies'))
  let view, actionId = '', slots = []

  function offers() {
    return panel.actions().filter(a => a.action_type === 'discard' || a.action_type.startsWith('remove_'))
  }

  function nextSelection(slot) {
    if (slots.includes(slot)) return slots.filter(value => value !== slot)
    return [...slots, slot].sort((a, b) => a - b)
  }

  function render() {
    if (!view) return
    const state = view.public_state
    el('stock-counts').textContent = '牌库 ' + state.draw + ' · 弃牌 ' + state.discard
    const marked = (state.seats || []).flatMap((seat, index) => {
      const badges = seatBadges(seat)
      if (!badges.length) return []
      const player = view.players[index]
      return [(player?.display_name || '') + ' · ' + badges.join('、')]
    })
    el('conditions').textContent = marked.length ? marked.join('；') : '场上没有状态牌。'

    const available = offers()
    const active = available.find(a => a.action_type === actionId) || available[0]
    operations.replaceChildren()
    hand.replaceChildren()
    el('exchange').hidden = !active && !panel.waiting
    confirm.disabled = true
    el('selection').textContent = panel.waiting ? '行动处理中…' : ''
    if (active) {
      actionId = active.action_type
      for (const offer of available) {
        const button = node('button', offer.label)
        button.type = 'button'
        button.setAttribute('aria-pressed', String(offer === active))
        button.addEventListener('click', () => {
          if (actionId === offer.action_type) return
          actionId = offer.action_type
          slots = []
          el('feedback').textContent = ''
          render()
        })
        operations.append(button)
      }
      // 候选组合来自本席的动作枚举。自救时可以先选一张牌，凑齐合法组合才能确认。
      const entries = choices(active)
      const combinations = entries.map(entry => entry.const.split(',').map(Number))
      handCards(view).forEach((card, index) => {
        const slot = index + 1
        const selected = slots.includes(slot)
        const next = nextSelection(slot)
        const button = node('button', undefined, 'hand-card')
        button.type = 'button'
        button.title = card.detail || card.alt
        button.setAttribute('aria-pressed', String(selected))
        button.disabled = !selected && !combinations.some(set => next.every(value => set.includes(value)))
        button.append(art(card.asset_id), node('span', card.alt))
        button.addEventListener('click', () => { slots = next; render() })
        hand.append(button)
      })
      const chosen = entries.find(entry => entry.const === slots.join(','))
      confirm.disabled = !chosen
      confirm.textContent = active.action_type === 'discard' ? '预填暗弃' : '预填自救'
      el('selection').textContent = chosen?.title || (slots.length ? '已选 ' + slots.length + ' 张，请继续选牌' : '请选择要暗弃的手牌')
    }
    reportSize()
  }

  confirm.addEventListener('click', () => {
    const action = offers().find(a => a.action_type === actionId)
    if (action) panel.submit(action, slots.join(','))
  })
  const panel = connect('supplies', {
    feedback: el('feedback'), render,
    selectDraft(type, value) {
      if (type === 'discard' || type?.startsWith('remove_')) {
        actionId = type
        slots = value.split(',').map(Number)
      } else {
        actionId = ''
        slots = []
      }
    },
    sync(message, changed) {
      if (changed) { actionId = ''; slots = [] }
      view = message.view
      render()
    },
  })
})()
