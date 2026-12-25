(() => {
  'use strict'
  const { faceName, faceAsset, observeSize } = window.MinePanel
  const button = document.getElementById('peek')
  const card = button.querySelector('.art')
  const label = button.querySelector('strong')
  const hint = document.getElementById('hint')
  const seat = document.getElementById('seat')
  let role, gold, holding

  function hide() {
    holding = null
    card.dataset.art = 'back'
    label.textContent = '按住查看身份'
    hint.textContent = '松开即隐藏'
  }

  function reveal(input) {
    if (button.disabled || holding !== null || document.hidden) return
    holding = input
    card.dataset.art = faceAsset(role)
    label.textContent = faceName(role)
    hint.textContent = '黄金 ' + gold + ' 块 · 松开隐藏'
  }

  button.addEventListener('pointerdown', event => {
    if (!event.isPrimary || event.button !== 0 || button.disabled) return
    button.setPointerCapture(event.pointerId)
    reveal(event.pointerId)
  })
  button.addEventListener('pointermove', event => {
    if (holding !== event.pointerId) return
    const { left, right, top, bottom } = button.getBoundingClientRect()
    if (!(event.buttons & 1) || event.clientX < left || event.clientX >= right ||
        event.clientY < top || event.clientY >= bottom) hide()
  })
  for (const type of ['pointerup', 'pointercancel', 'lostpointercapture']) {
    button.addEventListener(type, event => {
      if (holding === event.pointerId) hide()
    })
  }
  button.addEventListener('contextmenu', event => event.preventDefault())
  button.addEventListener('keydown', event => {
    if (event.key === 'Escape') hide()
    if (event.key !== ' ' && event.key !== 'Enter') return
    event.preventDefault()
    if (!event.repeat) reveal(event.key)
  })
  button.addEventListener('keyup', event => {
    if (holding === event.key) hide()
  })
  button.addEventListener('blur', hide)
  window.addEventListener('blur', hide)
  window.addEventListener('pagehide', hide)
  document.addEventListener('visibilitychange', hide)

  window.addEventListener('message', ({ source, data }) => {
    if (source !== parent || data?.type !== 'view_sync') return
    // 切席、换帽和复盘跳转均先盖牌。仅使用本席私有数据。
    hide()
    const view = data.view
    const player = view?.players?.find(p => p.actor_id === view.viewer_id)
    role = view?.private_state?.role
    gold = view?.private_state?.gold
    button.disabled = !player || !Number.isInteger(role)
    seat.textContent = button.disabled ? '' : player.seat_no + ' 号席'
  })
  observeSize(document.querySelector('main'))
  parent.postMessage({ type: 'ready' }, '*')
})()
