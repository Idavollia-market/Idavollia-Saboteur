/**
 * 矿坑面板与宿主的连接。每页独立订阅席位投影、上报尺寸，并校验当前轮次的候选值。
 */
(() => {
  'use strict'

  function node(tag, text, css) {
    const element = document.createElement(tag)
    if (text !== undefined) element.textContent = text
    if (css) element.className = css
    return element
  }

  function art(key) {
    const image = node('span', undefined, 'art')
    const reversed = key.endsWith('_r')
    image.dataset.art = reversed ? key.slice(0, -2) : key
    image.classList.toggle('reversed', reversed)
    image.setAttribute('aria-hidden', 'true')
    return image
  }

  function tableScene(view) {
    for (const item of view.ui_directives) {
      if (item.component === 'table_scene') return item
      if (item.component === 'row') {
        const table = item.children.find(child => child.component === 'table_scene')
        if (table) return table
      }
    }
  }

  function handCards(view) {
    return tableScene(view)?.zones.filter(zone => zone.slot === 'hand').flatMap(zone => zone.cards) || []
  }

  function field(action) {
    return Object.keys(action.payload_schema.properties).find(key => key !== 'card_id')
  }

  function choices(action) {
    if (!action) return []
    const schema = action.payload_schema.properties[field(action)]
    return schema?.oneOf || (schema?.enum || []).map(value => ({ const: value, title: value }))
  }

  function observeSize(stage, measure = () => Math.ceil(stage.getBoundingClientRect().height) + 1) {
    let frame = 0, lastHeight = 0
    function report() {
      if (frame) return
      frame = requestAnimationFrame(() => {
        frame = 0
        const height = measure()
        if (height !== lastHeight) {
          lastHeight = height
          parent.postMessage({ type: 'resize', height }, '*')
        }
      })
    }
    new ResizeObserver(report).observe(stage)
    window.addEventListener('resize', report)
    return report
  }

  function connect(id, { sync, render, feedback }) {
    let view, readOnly = true, pending = null, serial = 0
    const actions = () => !view || readOnly || pending ? [] : view.allowed_actions

    function submit(action, value) {
      if (!actions().includes(action) || !choices(action).some(choice => choice.const === value)) return
      const payload = { [field(action)]: value }
      const card = action.payload_schema.properties.card_id?.enum?.[0]
      if (card) payload.card_id = card
      pending = id + '-' + (++serial)
      feedback.textContent = ''
      parent.postMessage({
        type: 'action_submit', request_id: pending, action_type: action.action_type,
        payload, expected_phase_seq: view.phase_seq,
      }, '*')
      render()
    }

    window.addEventListener('message', event => {
      if (event.source !== parent) return
      const m = event.data
      if (m?.type === 'view_sync' && m.view) {
        const nextReadOnly = m.read_only === true
        const changed = !view || view.room_id !== m.view.room_id || view.viewer_id !== m.view.viewer_id
          || view.phase_seq !== m.view.phase_seq || readOnly !== nextReadOnly
        if (changed) {
          pending = null
          feedback.textContent = ''
        }
        view = m.view
        readOnly = nextReadOnly
        sync(m, changed)
      } else if (m?.type === 'action_result' && pending && pending === m.request_id && !m.ok) {
        // 成功时由新投影解锁；迟到的回执不能清除下一回合的点选。
        pending = null
        feedback.textContent = String(m.error || '行动未通过，请重新选择。')
        render()
      }
    })
    parent.postMessage({ type: 'ready' }, '*')
    return { actions, submit, get waiting() { return pending !== null } }
  }

  window.MinePanel = { node, art, tableScene, handCards, choices, observeSize, connect }
})()
