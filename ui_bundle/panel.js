/**
 * 矿坑棋盘。只按当前视角的牌位和动作候选绘图，预填时带回宿主下发的阶段序号。
 */
(() => {
  'use strict'
  const el = id => document.getElementById(id)
  const mine = el('mine'), hand = el('hand'), controls = el('controls')
  const motion = window.AtpSandboxMotion
  const { art, node, faceName, faceAsset, tileDetail, seatBadges, choices, handCards, observeSize, connect } = window.MinePanel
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
  function select(a) {
    if (!a) return
    reset(); actionId = a.action_type
    const first = choices(a)[0]
    if (actionId.startsWith('play_') && first) {
      const loc = location(first.const)
      if (loc?.turn !== null && loc?.turn !== undefined) flipped = loc.turn
      else if (choices(a).length === 1) selectedKey = first.const
    }
    el('feedback').textContent = ''
    render()
  }
  function coordinateOptions(a) {
    if (!a || !a.action_type.startsWith('play_')) return []
    return choices(a).map(o => ({ ...o, loc:location(o.const) })).filter(o => o.loc)
  }
  function showSeats() {
    const s = el('seats'); s.replaceChildren()
    view.players.forEach((seat,i) => {
      const state = view.public_state.seats[i]
      const badge = seatBadges(state).join(' · ')
      const pieces = [seat.seat_no + ' ' + seat.display_name, view.phase === 'setup' ? '' : state.count + ' 张', badge || '']
      if (state.score !== undefined) pieces.push(state.score + ' 金')
      const n = node('span', pieces.filter(Boolean).join(' · '), 'seat' + (view.active_speaker_id === seat.actor_id ? ' active' : ''))
      n.dataset.anchor = 'seat:' + seat.actor_id; s.append(n)
    })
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
    const selectedCard = handCards(view).find(c => c.instance_id === a?.payload_schema.properties.card_id?.enum?.[0])
    const options = coordinateOptions(a)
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
        ? btn('', () => { selectedKey = option.const; render() }, 'cell legal', selected)
        : btn('', () => inspectTile(tile), 'cell')
      cell.classList.toggle('selected', selected)
      if (tile) {
        const image = art(tile.face === 0 ? 'goal_back' : 'f' + tile.face)
        if (tile.flipped) image.classList.add('reversed')
        cell.append(image)
        cell.dataset.instanceId = 'cell:' + pos
      } else if (selected && selectedCard) {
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
  function showHand(a) {
    hand.replaceChildren()
    handCards(view).forEach((c,i) => {
      const own = actions().find(o => o.action_type === 'play_'+(i+1))
      const b = btn('',() => select(own),'hand-card',!!own && own === a)
      b.disabled = !own
      b.append(art(c.asset_id),node('span',c.alt)); b.title=c.detail || c.alt; b.dataset.instanceId=c.instance_id
      hand.append(b)
    })
  }
  // 大人数对局的目标列表可以很长，选择一项后由行动浮条确认。
  function choiceMenu(offer, entries) {
    const menu = node('select')
    menu.setAttribute('aria-label', offer.label)
    menu.add(new Option('请选择', ''))
    for (const entry of entries) menu.add(new Option(entry.title, entry.const))
    menu.value = selectedKey
    menu.addEventListener('change', () => {
      scheduler.preempt()
      selectedKey = menu.value
      render()
    })
    return menu
  }
  function showControls(a) {
    controls.replaceChildren()
    if (panel.waiting) {controls.append(node('p','行动处理中…','hint')); return}
    if (!actions().length) return
    if (view.phase === 'setup') {
      const menu = actions().find(o => o.action_type === 'choose_mode')
      if (!menu) return
      const modes=node('div',undefined,'modes')
      for (const choice of choices(menu)) {
        const base = choice.const === 'base'
        const b=btn('',()=>submit(menu,choice.const),'mode')
        const title=node('strong',choice.title)
        title.append(node('small',base?'3–10 人 · 隐藏身份与分金':'2–12 人 · 蓝绿矿队与水晶'))
        b.append(art(base?'f2411':'f2624'),title); modes.append(b)
      }
      controls.append(modes); return
    }
    if (view.phase !== 'dig') {
      const offer=actions()[0], row=node('div',undefined,'options')
      row.append(node('strong',offer.label))
      const entries = choices(offer)
      if (entries.length > 4) {
        const confirm = btn('预填选择', () => submit(offer, selectedKey), 'primary')
        confirm.disabled = !entries.some(entry => entry.const === selectedKey)
        row.append(choiceMenu(offer, entries), confirm)
      } else {
        for (const c of entries) row.append(btn(c.title,()=>submit(offer,c.const)))
      }
      controls.append(row); return
    }
    if (!a) {controls.append(node('p','点选手牌出牌，或在「矿井补给」暗弃换牌。','hint'));return}
    const geo=coordinateOptions(a), row=node('div',undefined,'options')
    if (geo.length) {
      if (geo[0].loc.turn !== null) {
        for (const side of [0,1]) {
          const b=btn(side?'倒放 180°':'正放',()=>{
            const previous = location(selectedKey)
            const rotated = previous && geo.find(o => o.loc.turn === side && o.loc.x === previous.x && o.loc.y === previous.y)
            flipped=side;selectedKey=rotated?.const || '';render()
          },undefined,flipped===side)
          b.disabled=!geo.some(o=>o.loc.turn===side);row.append(b)
        }
      }
      row.append(node('span','点选矿图亮格','hint'))
    } else {
      const entries = choices(a)
      if (entries.length > 4) row.append(choiceMenu(a, entries))
      else for (const c of entries) row.append(btn(c.title,()=>{selectedKey=c.const;render()},undefined,selectedKey===c.const))
    }
    const current=choices(a).find(c=>c.const===selectedKey)
    const send=btn(current?'预填 · '+current.title:'预填行动',()=>submit(a,selectedKey),'primary')
    send.disabled=!current;row.append(send,btn('重选',()=>{reset();render()}));controls.append(row)
  }
  function mineHeight() {
    const stage = el('stage'), play = el('play'), board = el('viewport'), side = el('side')
    if (board.hidden) return Math.ceil(stage.getBoundingClientRect().height) + 1
    // 宿主可限制面板高度。先上报理想尺寸，再按获配高度缩放矿图。
    const preferred = parseFloat(getComputedStyle(board).getPropertyValue('--preferred-map-height'))
    const surround = stage.offsetHeight - play.offsetHeight
    const stacked = !side.hidden && side.offsetTop > board.offsetTop
    const sideHeight = side.hidden ? 0 : side.offsetHeight
    const below = stacked ? sideHeight + parseFloat(getComputedStyle(play).rowGap) : 0
    const available = Math.max(80, window.innerHeight - surround - below - 1)
    const fitted = Math.min(preferred, available) + 'px'
    if (board.style.height !== fitted) board.style.height = fitted
    return surround + (stacked ? preferred + below : Math.max(preferred, sideHeight)) + 1
  }
  function render() {
    if (!view) return
    const a=active(), p=view.public_state
    el('heading').textContent=p.mode ? p.mode+' · 第 '+view.round_num+' 轮' : '矮人矿坑'
    el('summary').textContent=p.summary
    el('stocks').hidden=view.phase==='setup';el('draw').textContent='牌库 '+p.draw;el('discard').textContent='弃牌 '+p.discard
    showSeats();showMine(a);showHand(a);showControls(a)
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
      if (!type || type === 'discard' || type.startsWith('remove_')) return
      actionId = type
      selectedKey = value
      flipped = location(value)?.turn || 0
    },
    sync(m, changed) {
      if (view && (view.room_id !== m.view.room_id || view.viewer_id !== m.view.viewer_id
          || (m.read_only && !m.presentation && m.view.phase_seq <= view.phase_seq))) {
        scheduler.resetHistory()
      }
      if (changed) {
        if (el('tile-detail').open) el('tile-detail').close()
        previousAnchors=anchors();scheduler.preempt();reset()
      }
      view=m.view
      playSpeed=Number.isFinite(m.speed) && m.speed>0 ? m.speed : 1
      scheduler.setSpeed(playSpeed);render()
      if (!m.presentation) scheduler.preempt()
      else scheduler.schedule(m.presentation)
    },
  })
  const { actions, submit } = panel
})()
