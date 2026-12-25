/**
 * 矿坑棋盘。只按当前视角的牌位和动作候选绘图，预填时带回宿主下发的阶段序号。
 */
(() => {
  'use strict'
  const el = id => document.getElementById(id)
  const mine = el('mine'), hand = el('hand'), controls = el('controls')
  const motion = window.AtpSandboxMotion
  const { art, node, faceName, faceAsset, tileDetail, choices, handCards, observeSize, connect } = window.MinePanel
  let view
  let actionId = '', selectedKey = '', flipped = 0
  let previousAnchors = new Map()
  function btn(label, fn, css, active = false) {
    const b = node('button', label, css)
    b.type = 'button'
    if (active) b.setAttribute('aria-pressed', 'true')
    b.addEventListener('click', () => { scheduler.preempt(); fn() })
    return b
  }
  const active = () => actions().find(a => a.action_type === actionId)
  function location(key) {
    const path = /^\((-?\d+),(-?\d+)\) · (正放|倒放)$/.exec(key)
    if (path) return { x:Number(path[1]), y:Number(path[2]), turn:Number(path[3] === '倒放') }
    const cell = /^(-?\d+),(-?\d+)$/.exec(key)
    return cell && { x:Number(cell[1]), y:Number(cell[2]), turn:null }
  }
  function reset() { actionId = ''; selectedKey = ''; flipped = 0 }
  function clearSelection() {
    panel.cancel()
    supplies.selectDraft()
    el('feedback').textContent = ''
    reset()
    render()
  }
  function select(a) {
    if (!a) return
    if (a.action_type === actionId) return clearSelection()
    const entries = choices(a)
    const loc = location(entries[0]?.const)
    // 唯一非地图目标可直接复核。即使只剩一个落点，也等玩家点中它。
    if (!loc && entries.length === 1) return prepare(a, entries[0].const)
    panel.cancel()
    supplies.selectDraft()
    reset(); actionId = a.action_type
    flipped = loc?.turn || 0
    el('feedback').textContent = ''
    render()
  }
  function coordinateOptions(a) {
    if (!a || !a.action_type.startsWith('play_')) return []
    return choices(a).map(o => ({ ...o, loc:location(o.const) })).filter(o => o.loc)
  }
  function inspectTile(tile) {
    const label = '(' + tile.pos[0] + ',' + tile.pos[1] + ') ' + faceName(tile.face)
    el('tile-title').textContent = label
    el('tile-face').replaceChildren(art(faceAsset(tile.face, !!tile.flipped)))
    el('tile-text').textContent = tileDetail(tile)
    el('tile-detail').showModal()
  }
  function showMine(a) {
    const tiles = view.public_state.tiles || []
    el('viewport').hidden = !tiles.length
    mine.replaceChildren()
    if (!tiles.length) return
    const selectedCard = handCards(view).find(c => c.instance_id === a?.payload_schema.properties.card_id?.oneOf?.[0]?.const)
    const options = panel.external ? [] : coordinateOptions(a)
    const placed = new Map(tiles.map(t => [t.pos.join(','), t]))
    const targets = new Map()
    const xs = tiles.map(t => t.pos[0]), ys = tiles.map(t => t.pos[1])
    // 两个方向共用同一组边界，切换方向不会挪动已铺好的路。
    for (const option of options) {
      const { x, y, turn } = option.loc
      xs.push(x); ys.push(y)
      if (turn === null || turn === flipped) targets.set(x + ',' + y, option)
    }
    const minX = Math.min(...xs), maxX = Math.max(...xs), minY = Math.min(...ys), maxY = Math.max(...ys)
    const cols = maxX - minX + 1, rows = maxY - minY + 1
    mine.style.setProperty('--cols', cols)
    mine.style.setProperty('--rows', rows)
    mine.append(node('div', undefined, 'grid-bed'))
    function place(element, col, row) {
      element.style.gridColumnStart = col
      element.style.gridRowStart = row
      mine.append(element)
    }
    for (let x = minX; x <= maxX; x += Math.ceil(cols / 12))
      place(node('span', String(x), 'tick'), x - minX + 2, 1)
    for (let y = minY; y <= maxY; y += Math.ceil(rows / 12))
      place(node('span', String(y), 'tick'), 1, y - minY + 2)
    for (const pos of new Set([...placed.keys(), ...targets.keys()])) {
      const tile = placed.get(pos), option = targets.get(pos)
      const [x, y] = tile ? tile.pos : [option.loc.x, option.loc.y]
      const selected = !!option && selectedKey === option.const
      const cell = option
        ? btn('', () => prepare(a, option.const), 'cell legal', selected)
        : btn('', () => inspectTile(tile), 'cell')
      cell.classList.toggle('selected', selected)
      if (tile) {
        const image = art(tile.face === 0 ? 'goal_back' : 'f' + tile.face)
        if (tile.flipped) image.classList.add('reversed')
        cell.append(image)
        cell.dataset.instanceId = 'cell:' + pos
      } else if (option && selectedCard && option.loc.turn !== null) {
        cell.classList.toggle('preview', !selected)
        const image = art(selectedCard.asset_id)
        if (flipped) image.classList.add('reversed')
        cell.append(image)
      }
      cell.title = option?.title || (tile?.face === 0 ? '未知终点' : '查看矿道') + ' (' + pos + ')'
      cell.setAttribute('aria-label', cell.title)
      if (!option) cell.setAttribute('aria-haspopup', 'dialog')
      place(cell, x - minX + 2, y - minY + 2)
    }
  }
  function portLabel([mask, code]) {
    const ports = ['北','东','南','西'].filter((_, i) => mask & (1 << i)).join('、')
    return ['接口 ' + ports, ports + ' · 接口冲突', '梯子须邻接矿道且远离终点', ports + ' · 未连通起点'][code]
  }
  function showHand(a) {
    hand.replaceChildren()
    handCards(view).forEach((c,i) => {
      const own = actions().find(o => o.action_type === 'play_'+(i+1))
      const b = btn('',() => select(own),'hand-card',!!own && own === a)
      const info = view.private_state.hand[i]
      const reason = info.blocked ? '工具损坏或受困，请先解除限制' : info.directions?.map(portLabel).join(' ／ ')
      b.disabled = panel.external || (!own && !reason)
      if (!own && reason) b.addEventListener('click', () => { el('feedback').textContent = reason })
      b.append(art(c.asset_id),node('span',c.alt)); b.title=c.detail || c.alt; b.dataset.instanceId=c.instance_id
      hand.append(b)
    })
  }
  // 大人数对局的目标列表可以很长，选择一项后由行动浮条确认。
  function choiceMenu(offer, entries) {
    const menu = node('select')
    menu.setAttribute('aria-label', offer.label)
    const placeholder = new Option('请选择', '')
    placeholder.disabled = true
    menu.add(placeholder)
    for (const entry of entries) menu.add(new Option(entry.title, entry.const))
    menu.value = selectedKey
    menu.addEventListener('change', () => {
      scheduler.preempt()
      prepare(offer, menu.value)
    })
    return menu
  }
  function showControls(a) {
    controls.replaceChildren()
    if (panel.waiting) {controls.append(node('p','行动处理中…','hint')); return}
    if (!actions().length) return
    if (panel.external) {
      controls.append(node('p','请在底部完成或取消当前操作。','hint'))
      return
    }
    if (view.phase !== 'dig') a = actions()[0]
    if (!a) {controls.append(node('p','选手牌 → 选方向 → 点亮格预览。换牌请点「矿井补给」。','hint'));return}
    const entries = choices(a)
    const current = entries.find(c => c.const === selectedKey)
    const title = node('div', undefined, 'action-title')
    title.append(node('strong', a.label))
    if (actionId) title.append(btn('取消', clearSelection))
    controls.append(title)
    const geo=coordinateOptions(a), row=node('div',undefined,'options')
    if (geo.length) {
      if (geo[0].loc.turn !== null) {
        for (const side of [0,1]) {
          const b=btn(side?'倒放 180°':'正放',()=>{
            const previous = location(selectedKey)
            const rotated = previous && geo.find(o => o.loc.turn === side && o.loc.x === previous.x && o.loc.y === previous.y)
            if (flipped === side) return
            if (rotated) return prepare(a, rotated.const)
            panel.cancel()
            flipped=side;selectedKey='';render()
          },undefined,flipped===side)
          b.disabled=!geo.some(o=>o.loc.turn===side);row.append(b)
        }
      }
      const card = view.private_state.hand?.[Number(a.action_type.slice(5))-1]
      const count = geo.filter(o => o.loc.turn === null || o.loc.turn === flipped).length
      row.append(node('span',[card?.directions && portLabel(card.directions[flipped]), count + ' 个可选位置'].filter(Boolean).join(' · '),'hint'))
      if (card?.directions && !geo.some(o => o.loc.turn === 1-flipped))
        row.append(node('span','另一方向 · ' + portLabel(card.directions[1-flipped]),'hint'))
    } else if (!supplies.isSupply(a.action_type)) {
      if (entries.length > 4) row.append(choiceMenu(a, entries))
      else if (!current || entries.length > 1) {
        for (const c of entries) row.append(btn(c.title,()=>prepare(a,c.const),undefined,selectedKey===c.const))
      }
    }
    if (row.childElementCount) controls.append(row)
    if (current && panel.ready) {
      const review = node('div', undefined, 'review')
      const pos = location(current.const)
      const label = pos && pos.turn !== null ? '已选亮格 · ' + (pos.turn ? '倒放 180°' : '正放') : current.title
      review.append(node('strong', label), node('span', '按 Enter 或点击底部确认'))
      controls.append(review)
    } else if (geo.length) {
      controls.append(node('p', '点击矿图上的亮格选择位置', 'hint'))
    }
  }
  function mineHeight(autoHeight) {
    const stage = el('stage'), play = el('play'), board = el('viewport'), side = el('side')
    if (board.hidden) return Math.ceil(stage.getBoundingClientRect().height) + 1
    if (autoHeight) {
      if (board.style.height) board.style.height = ''
      return Math.ceil(stage.getBoundingClientRect().height) + 1
    }
    // 宿主分配高度时按获配视口缩放矿图，停止主动上报 resize。
    const preferred = parseFloat(getComputedStyle(board).getPropertyValue('--preferred-map-height'))
    const surround = stage.offsetHeight - play.offsetHeight
    const stacked = !side.hidden && side.offsetTop > board.offsetTop
    const sideHeight = side.hidden ? 0 : side.offsetHeight
    const below = stacked ? sideHeight + parseFloat(getComputedStyle(play).rowGap) : 0
    const minimum = stacked ? Math.min(300, window.innerWidth * .6) : 180
    const available = Math.max(minimum, document.body.clientHeight - surround - below - 1)
    const fitted = Math.min(preferred, available) + 'px'
    if (board.style.height !== fitted) board.style.height = fitted
    return 0
  }
  // 只读本席已获授权的侦查记录。松开、失焦、换帽和切席时均清掉正文。
  const hold = el('hold-intel'), result = el('intel-result')
  let intel = [], held = null
  function conceal() {
    held = null
    result.hidden = true
    result.replaceChildren()
  }
  function reveal(input) {
    if (!intel.length || held !== null || document.hidden) return
    held = input
    result.replaceChildren(...intel.map(({seat,face}) =>
      node('p', seat + ' 号席 · ' + faceName(face))))
    result.hidden = false
  }
  hold.addEventListener('pointerdown', e => {
    if (!e.isPrimary || e.button !== 0) return
    hold.setPointerCapture(e.pointerId)
    reveal(e.pointerId)
  })
  hold.addEventListener('keydown', e => {
    if (e.key === 'Escape') conceal()
    if (e.key !== ' ' && e.key !== 'Enter') return
    e.preventDefault()
    if (!e.repeat) reveal(e.key)
  })
  hold.addEventListener('keyup', e => { if (held === e.key) conceal() })
  for (const type of ['pointerup','lostpointercapture','pointercancel','blur']) hold.addEventListener(type,conceal)
  hold.addEventListener('contextmenu', e => e.preventDefault())
  window.addEventListener('blur',conceal)
  window.addEventListener('pagehide',conceal)
  document.addEventListener('visibilitychange',conceal)
  function syncIntel(next) {
    conceal()
    const mine = next.private_state
    intel = Number.isInteger(mine?.role) && Array.isArray(mine.inspected) ? mine.inspected : []
    el('intel').hidden = !intel.length
    el('intel-notice').textContent = intel.length ? '侦查记录 · ' + intel.length + ' 人 · 仅自己可见' : ''
  }
  function render() {
    if (!view) return
    const a=active(), p=view.public_state
    el('heading').textContent=p.mode ? p.mode+' · 第 '+view.round_num+' 轮' : '矮人矿坑'
    el('summary').textContent=p.summary
    const results = el('results')
    results.replaceChildren()
    p.seats.forEach((seat, index) => {
      if (seat.role === undefined) return
      const player = view.players[index]
      const score = seat.score === undefined ? '' : ' · ' + seat.score + ' 金'
      results.append(node('span', player.seat_no + ' 号 ' + player.display_name + ' · ' + faceName(seat.role) + score))
    })
    el('stocks').hidden=false;el('draw').textContent='牌库 '+p.draw;el('discard').textContent='弃牌 '+p.discard
    supplies.sync(view)
    showMine(a);showHand(a);showControls(a)
    el('side').hidden = !hand.childElementCount && !controls.childElementCount && !el('feedback').textContent
    reportSize()
  }

  function anchors() {
    const result=new Map()
    for (const n of document.querySelectorAll('[data-anchor],[data-instance-id]')) {
      const key=n.dataset.anchor || 'instance:'+n.dataset.instanceId
      result.set(key,{element:n,rect:n.getBoundingClientRect()})
    }
    return result
  }
  function cleanup() {
    el('motion').replaceChildren()
    for (const n of document.querySelectorAll('.in-flight')) n.classList.remove('in-flight')
    el('queue').hidden=true
  }
  const scheduler=motion.createSandboxMotionScheduler({
    root:el('stage'),
    onComplete:cleanup,
    onGroup({cues,mode}) {
      cleanup()
      const now=anchors()
      for (const cue of cues) {
        const startKey=motion.anchorKey(cue.from), endKey=motion.anchorKey(cue.to)
        const start=previousAnchors.get(startKey)||now.get(startKey), end=now.get(endKey)
        if (end && (start || cue.kind==='flip')) {
          const a=(start || end).rect, b=end.rect
          const width=Math.min(96,b.width || 60),height=width*1.43
          const f=art(cue.card_asset || cue.subject?.asset_id || 'back')
          f.classList.add('fly')
          Object.assign(f.style,{left:(b.left+(b.width-width)/2)+'px',top:(b.top+(b.height-height)/2)+'px',width:width+'px',height:height+'px'})
          el('motion').append(f)
          if (endKey.startsWith('instance:')) end.element.classList.add('in-flight')
          const dx=a.left+a.width/2-b.left-b.width/2,dy=a.top+a.height/2-b.top-b.height/2
          const rot=f.classList.contains('reversed')?' rotate(180deg)':''
          f.animate([{transform:(cue.kind==='flip'?'rotateY(90deg)':'translate('+dx+'px,'+dy+'px)')+rot},{transform:'translate(0,0)'+rot}],{duration:Math.round(300/playSpeed),fill:'both',easing:'ease-out'})
        }
      }
      if (mode==='queue') {el('cue').textContent=cues.find(c=>c.title)?.title || '矿道结算';el('queue').hidden=false}
    },
  })
  let playSpeed=1
  el('tile-close').addEventListener('click', () => el('tile-detail').close())
  el('skip').addEventListener('click',()=>scheduler.skip())
  const reportSize = observeSize(el('stage'), mineHeight)
  const panel = connect('mine', {
    render, feedback: el('feedback'),
    selectDraft(type, value) {
      reset()
      supplies.selectDraft(type, value)
      if (!type) return
      actionId = type
      selectedKey = value || ''
      flipped = location(value)?.turn || 0
    },
    sync(m, changed) {
      if (view && (view.room_id !== m.view.room_id || view.viewer_id !== m.view.viewer_id
          || (m.read_only && !m.presentation && m.view.phase_seq <= view.phase_seq))) {
        scheduler.resetHistory()
      }
      if (changed) {
        if (el('tile-detail').open) el('tile-detail').close()
        supplies.reset()
        previousAnchors=anchors();scheduler.preempt();reset()
      }
      syncIntel(m.view)
      view=m.view
      playSpeed=Number.isFinite(m.speed) && m.speed>0 ? m.speed : 1
      scheduler.setSpeed(playSpeed);render()
      if (!m.presentation) scheduler.preempt()
      else scheduler.schedule(m.presentation)
    },
  })
  const { actions, prepare } = panel
  const supplies = window.createSupplies(panel, () => scheduler.preempt(), clearSelection)
})()
