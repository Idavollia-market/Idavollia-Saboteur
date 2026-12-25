/**
 * 矿坑面板与宿主的连接。每页独立订阅席位投影、上报尺寸，在本地映射紧凑牌面号并校验候选值。
 */
(() => {
  'use strict'

  const LADDER = new Set([1921, 1922, 1924, 1932])
  const CRYSTAL = new Set([1917, 1919, 1923, 1925, 1929, 1930, 1931, 1933])
  const BLUE_DOOR = new Set([1914, 1915, 1916])
  const GREEN_DOOR = new Set([1918, 1920, 1928])
  const FIXED_NAMES = {
    0: '未知终点', 200: '破坏矿车', 201: '打破矿灯', 202: '折断矿镐',
    203: '修理矿镐', 204: '修理矿车', 205: '修理矿灯', 206: '修理灯或车',
    207: '修理镐或灯', 208: '修理镐或车', 209: '塌方', 210: '藏宝图',
    1900: '塌方', 1901: '陷阱', 1902: '打小手', 1903: '解放', 1904: '偷窃',
    1905: '侦查', 1906: '交换帽子', 1907: '交换手牌', 1908: '立交桥',
    1910: '双弯道', 1911: '双弯道', 2529: '矿井入口', 2704: '石头',
    2805: '金矿', 2903: '石头', 2621: '蓝方好矮人', 2622: '工头',
    2623: '地质学家', 2624: '绿色好矮人', 2625: '奸商',
    3000: '一块黄金', 3001: '两块黄金', 3002: '三块黄金',
  }
  const ACTION_DETAILS = {
    200: '放到另一席面前，使其无法铺路；同一工具不能重复损坏。',
    201: '放到另一席面前，使其无法铺路；同一工具不能重复损坏。',
    202: '放到另一席面前，使其无法铺路；同一工具不能重复损坏。',
    203: '移除一席面前的一件匹配的损坏工具。',
    204: '移除一席面前的一件匹配的损坏工具。',
    205: '移除一席面前的一件匹配的损坏工具。',
    206: '移除一席面前的一件匹配的损坏工具。',
    207: '移除一席面前的一件匹配的损坏工具。',
    208: '移除一席面前的一件匹配的损坏工具。',
    209: '移除一格已有坑道。起点与三个终点受保护。',
    1900: '移除一格已有坑道。起点与三个终点受保护。',
    210: '私看一张仍暗置的终点牌。',
    1901: '困住另一席，使其不能铺路、分金或偷金。',
    1902: '移除一席面前的偷窃。',
    1903: '移除一席面前的陷阱。',
    1904: '放在自己面前，轮末可以偷一块黄金。',
    1905: '私看另一席的当前身份。',
    1906: '指定一席（可选自己），暗弃身份，换未发的一张。',
    1907: '与另一席交换全部余牌，由对方补一张。',
  }
  const DIRS = [[1, '上'], [2, '右'], [4, '下'], [8, '左']]

  function passages(face) {
    if (face === 2529 || face === 2805 || (face >= 214 && face <= 218) || face === 1917) return [15]
    if (face === 2704 || face === 246 || face === 1921) return [9]
    if (face === 2903 || face === 240 || face === 241 || face === 244 || face === 1932) return [3]
    if ((face >= 211 && face <= 213) || face === 1915) return [5]
    if (face === 219 || face === 1924 || face === 1930) return [8]
    if (face === 220 || face === 221 || face === 1914 || face === 1918) return [10]
    if (face === 222 || face === 226 || face === 227 || face === 1929) return [7]
    if (face === 223 || face === 224) return [13]
    if (face === 225) return [2, 8]
    if (face === 228) return [2, 4, 8]
    if (face === 229) return [1, 2, 8]
    if (face === 230 || face === 1922 || face === 1931) return [4]
    if ((face >= 231 && face <= 233) || face === 235) return [11]
    if (face === 234 || face === 1925 || face === 1933) return [14]
    if (face === 236) return [1, 4]
    if (face === 237) return [1, 4, 8]
    if (face === 238) return [2, 4]
    if (face === 239) return [4, 8]
    if (face === 242 || face === 245 || face === 1916) return [12]
    if (face === 243 || face === 247 || face === 1928) return [6]
    if (face === 1908) return [5, 10]
    if (face === 1909) return [3, 4]
    if (face === 1910) return [3, 12]
    if (face === 1911) return [9, 6]
    if (face === 1912) return [10, 1, 4]
    if (face === 1913) return [6, 1]
    if (face === 1919) return [10, 4]
    if (face === 1920 || face === 1926) return [5, 2]
    if (face === 1923) return [13, 2]
    if (face === 1927) return [5, 2, 8]
    return []
  }

  function faceName(face) {
    if (Object.prototype.hasOwnProperty.call(FIXED_NAMES, face)) return FIXED_NAMES[face]
    if (face >= 2411 && face <= 2416) return '好矮人'
    if ((face >= 2417 && face <= 2420) || (face >= 2626 && face <= 2628)) return '坏矮人'
    if (LADDER.has(face)) return '梯道'
    if (CRYSTAL.has(face)) return '水晶坑道'
    if (BLUE_DOOR.has(face)) return '蓝门'
    if (GREEN_DOOR.has(face)) return '绿门'
    if ((face >= 211 && face <= 213) || face === 220 || face === 221) return '直道'
    if (face >= 214 && face <= 218) return '十字路口'
    if ((face >= 222 && face <= 224) || face === 226 || face === 227 || (face >= 231 && face <= 235)) return '三岔路'
    if (face >= 240 && face <= 247) return '弯道'
    if (face === 1909 || face === 1912 || face === 1913 || face === 1926 || face === 1927) return '带岔口的坑道'
    return '断头路'
  }

  function faceAsset(face, flipped = false) {
    if (face === 0) return 'goal_back'
    return flipped ? 'f' + face + '_r' : 'f' + face
  }

  function formatPassages(face, flipped = false) {
    return passages(face).map(group => {
      const ports = flipped ? (((group << 2) | (group >> 2)) & 15) : group
      return DIRS.filter(([bit]) => (ports & bit) !== 0).map(([, label]) => label).join('—')
    }).join(' / ')
  }

  function pathNote(face) {
    if (LADDER.has(face)) return '；与起点互通，不能紧邻终点'
    if (CRYSTAL.has(face)) return '；可见水晶 +1'
    if (BLUE_DOOR.has(face) || GREEN_DOOR.has(face)) return '；结算时仅同色矿队可通过'
    return ''
  }

  function faceDetail(face) {
    if (passages(face).length) return '正放：' + formatPassages(face, false) + pathNote(face)
    return ACTION_DETAILS[face] || faceName(face)
  }

  function tileDetail(tile) {
    if (!tile || tile.face === 0) return '尚未公开'
    return (tile.flipped ? '倒放' : '正放') + ' · ' + formatPassages(tile.face, !!tile.flipped) + pathNote(tile.face)
  }

  function seatBadges(seat) {
    if (!seat) return []
    const badges = (seat.marks || []).map(faceName)
    if (seat.role !== undefined) badges.push(faceName(seat.role))
    return badges
  }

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

  function handCards(view) {
    const hand = view.private_state && view.private_state.hand
    if (!Array.isArray(hand)) return []
    return hand.map((card, index) => ({
      instance_id: card.card_id,
      asset_id: faceAsset(card.face, false),
      alt: (index + 1) + ' · ' + faceName(card.face),
      detail: faceDetail(card.face),
    }))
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
    let frame = 0, lastHeight = 0, autoHeight = false
    function report() {
      if (frame) return
      frame = requestAnimationFrame(() => {
        frame = 0
        const height = measure(autoHeight) + document.body.getBoundingClientRect().top
        if (!autoHeight) return
        if (Number.isFinite(height) && height > 0 && height !== lastHeight) {
          lastHeight = height
          parent.postMessage({ type: 'resize', height }, '*')
        }
      })
    }
    window.addEventListener('message', event => {
      if (event.source !== parent || event.data?.type !== 'layout_mode') return
      autoHeight = event.data.height === 'auto'
      document.documentElement?.classList?.toggle('layout-allocated', !autoHeight)
      if (autoHeight) lastHeight = 0
      report()
    })
    new ResizeObserver(report).observe(stage)
    window.addEventListener('resize', report)
    return report
  }

  function connect(id, { sync, render, feedback, selectDraft }) {
    let view, readOnly = true
    const draft = window.connectDraft((state, message) => {
      feedback.textContent = message
      const action = view.allowed_actions.find(a => a.action_type === state.action_type)
      const value = action && state.payload?.[field(action)]
      const choice = choices(action).find(o => o.const === value)
      selectDraft(action?.action_type, choice?.const)
      render()
    })
    const actions = () => !view || readOnly || draft.busy ? [] : view.allowed_actions

    function prepare(action, value) {
      if (!actions().includes(action) || !choices(action).some(choice => choice.const === value)) return
      const payload = { [field(action)]: value }
      const card = action.payload_schema.properties.card_id?.oneOf?.[0]?.const
      if (card) payload.card_id = card
      draft.update(action.action_type, payload)
    }

    window.addEventListener('message', event => {
      if (event.source !== parent) return
      const m = event.data
      if (m?.type === 'view_sync' && m.view) {
        const nextReadOnly = m.read_only === true
        const changed = !view || view.room_id !== m.view.room_id || view.viewer_id !== m.view.viewer_id
          || view.phase_seq !== m.view.phase_seq || readOnly !== nextReadOnly
        if (changed) {
          feedback.textContent = ''
        }
        view = m.view
        readOnly = nextReadOnly
        sync(m, changed)
      }
    })
    parent.postMessage({ type: 'ready' }, '*')
    return {
      actions, prepare, cancel: draft.cancel,
      get waiting() { return draft.busy },
      get external() { return !!draft.state.action_type && !draft.owned },
      get ready() { return draft.state.ready && !draft.busy },
    }
  }

  window.MinePanel = {
    node, art, faceName, faceAsset, tileDetail, seatBadges,
    handCards, choices, observeSize, connect,
  }
})()
