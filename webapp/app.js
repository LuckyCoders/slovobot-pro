const tg = window.Telegram?.WebApp;
if (tg) {
  tg.ready();
  tg.expand();
}

const state = {
  chatId: null,
  chatTitle: 'Словобот App',
  isAdmin: false,
  archiveTexts: true,
  profanityFilter: false,
  optedOut: false,
  activeTab: 'quiz',
  quizMode: 'daily',
  quizView: 'play', // play | board | settings
  session: null,
  statsPeriod: '30d',
  blobUrls: [],
  viewGen: 0,
};

const $title = document.getElementById('chat-title');
const $sub = document.getElementById('chat-sub');
const $tabs = document.getElementById('main-tabs');
const $content = document.getElementById('content');
const $btnSettings = document.getElementById('btn-settings');
const $toast = document.getElementById('toast');

function el(tag, attrs = {}, children = []) {
  const node = document.createElement(tag);
  for (const [k, v] of Object.entries(attrs)) {
    if (k === 'class') node.className = v;
    else if (k === 'text') node.textContent = v;
    else if (k.startsWith('on') && typeof v === 'function') {
      node.addEventListener(k.slice(2).toLowerCase(), v);
    } else if (v !== false && v !== null && v !== undefined) {
      node.setAttribute(k, v === true ? '' : String(v));
    }
  }
  for (const child of children) {
    if (child !== null && child !== undefined) {
      node.appendChild(typeof child === 'string' ? document.createTextNode(child) : child);
    }
  }
  return node;
}

function clear(node) {
  while (node.firstChild) node.removeChild(node.firstChild);
}

function revokeBlobs() {
  for (const u of state.blobUrls) URL.revokeObjectURL(u);
  state.blobUrls = [];
}

let toastTimer = null;
function showToast(msg) {
  $toast.textContent = msg;
  $toast.classList.remove('hidden');
  if (toastTimer) clearTimeout(toastTimer);
  toastTimer = setTimeout(() => $toast.classList.add('hidden'), 2600);
}

function haptic(type, val) {
  try {
    if (type === 'impact') tg?.HapticFeedback?.impactOccurred(val || 'light');
    else tg?.HapticFeedback?.notificationOccurred(val || 'success');
  } catch (_) {}
}

function authHeaders(extra = {}) {
  const initData = tg?.initData || '';
  return {
    Authorization: `tma ${initData}`,
    ...extra,
  };
}

async function apiJson(path, opts = {}) {
  const headers = authHeaders(opts.body ? { 'Content-Type': 'application/json' } : {});
  const resp = await fetch(path, {
    method: opts.method || 'GET',
    headers,
    body: opts.body ? JSON.stringify(opts.body) : undefined,
  });
  const data = await resp.json().catch(() => ({}));
  if (!resp.ok) {
    throw new Error(data.message || 'Ошибка запроса к серверу.');
  }
  return data;
}

async function loadAuthImage(url, imgEl, fallbackNode, onReady, onFail) {
  try {
    const resp = await fetch(url, { headers: authHeaders() });
    if (!resp.ok) throw new Error('img');
    const blob = await resp.blob();
    const objUrl = URL.createObjectURL(blob);
    state.blobUrls.push(objUrl);
    imgEl.src = objUrl;
    imgEl.classList.remove('hidden');
    if (fallbackNode) fallbackNode.classList.add('hidden');
    if (onReady) onReady();
  } catch (_) {
    if (fallbackNode) fallbackNode.textContent = 'Не удалось загрузить карточку.';
    if (onFail) onFail();
  }
}

async function bootstrap(startappOverride = null) {
  clear($content);
  $content.appendChild(el('div', { class: 'card muted', text: 'Подключаемся к чату...' }));
  const startapp =
    startappOverride ||
    tg?.initDataUnsafe?.start_param ||
    new URLSearchParams(window.location.search).get('startapp') ||
    '';

  try {
    const qs = startapp ? `?startapp=${encodeURIComponent(startapp)}` : '';
    const data = await apiJson(`/api/v1/bootstrap${qs}`);

    if (Array.isArray(data.chats)) {
      renderChatPicker(data.chats);
      return;
    }

    state.chatId = data.chat_id;
    state.chatTitle = data.chat_title || 'Групповой чат';
    state.isAdmin = Boolean(data.is_admin);
    state.archiveTexts = Boolean(data.archive_texts);
    state.profanityFilter = Boolean(data.quiz_profanity_filter);
    state.optedOut = Boolean(data.quiz_opted_out);
    state.activeTab = data.tab === 'stats' ? 'stats' : 'quiz';

    $title.textContent = state.chatTitle;
    $sub.textContent = state.isAdmin ? 'Администратор чата' : 'Участник чата';
    $tabs.classList.remove('hidden');
    $btnSettings.classList.remove('hidden');
    syncTabs();
    renderActiveTab();
  } catch (err) {
    clear($content);
    $content.appendChild(
      el('div', { class: 'card' }, [
        el('div', { class: 'card-title', text: 'Не удалось открыть приложение' }),
        el('div', { class: 'muted', text: err.message }),
      ])
    );
  }
}

function renderChatPicker(chats) {
  $title.textContent = 'Выберите чат';
  $sub.textContent = 'Доступные группы с включенным Mini App';
  $tabs.classList.add('hidden');
  $btnSettings.classList.add('hidden');
  clear($content);

  if (!chats.length) {
    $content.appendChild(
      el('div', { class: 'card' }, [
        el('div', { class: 'card-title', text: 'Пока нет доступных чатов' }),
        el('div', {
          class: 'muted',
          text: 'Отправьте /app в группе, где включен модуль Mini App (включается админом в /settings).',
        }),
      ])
    );
    return;
  }

  const card = el('div', { class: 'card' });
  for (const chat of chats) {
    card.appendChild(
      el(
        'button',
        {
          class: 'btn secondary',
          style: 'margin-bottom:8px;text-align:left',
          text: `💬 ${chat.title}`,
          onClick: () => {
            haptic('impact', 'light');
            bootstrap(chat.startapp);
          },
        },
        []
      )
    );
  }
  $content.appendChild(card);
}

function syncTabs() {
  document.querySelectorAll('.tab-btn').forEach((btn) => {
    btn.classList.toggle('active', btn.dataset.tab === state.activeTab);
  });
}

function renderActiveTab() {
  revokeBlobs();
  if (state.activeTab === 'stats') {
    renderStatsTab();
  } else {
    renderQuizTab();
  }
}

// ============================================================================
// TAB 1: GUESS THE QUOTE
// ============================================================================
const QUIZ_MODES = [
  { id: 'daily', label: '🔥 Цитата дня' },
  { id: 'party_all', label: '🎲 Пати' },
  { id: 'party_gold', label: '🏆 Золотой фонд' },
  { id: 'party_fresh', label: '✨ Свежак' },
  { id: 'party_old', label: '🏺 Археология' },
];

function renderQuizTab() {
  clear($content);

  const pills = el('div', { class: 'pills' });
  for (const m of QUIZ_MODES) {
    pills.appendChild(
      el('button', {
        class: `pill${state.quizView === 'play' && state.quizMode === m.id ? ' active' : ''}`,
        text: m.label,
        onClick: () => {
          haptic('impact', 'light');
          state.quizMode = m.id;
          state.quizView = 'play';
          startQuiz(m.id);
        },
      })
    );
  }
  pills.appendChild(
    el('button', {
      class: `pill${state.quizView === 'board' ? ' active' : ''}`,
      text: '🏆 Рейтинг',
      onClick: () => {
        haptic('impact', 'light');
        state.quizView = 'board';
        renderQuizLeaderboard('day');
      },
    })
  );
  $content.appendChild(pills);

  if (state.quizView === 'settings') {
    renderQuizSettings();
  } else if (state.quizView === 'board') {
    renderQuizLeaderboard('day');
  } else {
    startQuiz(state.quizMode);
  }
}

async function startQuiz(mode) {
  const gen = ++state.viewGen;
  const stage = el('div', { id: 'quiz-stage' }, [
    el('div', { class: 'card muted', text: 'Подбираем цитаты чата...' }),
  ]);
  const old = document.getElementById('quiz-stage');
  if (old) old.replaceWith(stage);
  else $content.appendChild(stage);

  try {
    const data = await apiJson('/api/v1/quiz/start', {
      method: 'POST',
      body: { chat_id: state.chatId, mode },
    });
    if (gen !== state.viewGen) return;
    state.session = data;
    renderQuizStage(data);
  } catch (err) {
    if (gen !== state.viewGen) return;
    clear(stage);
    stage.appendChild(
      el('div', { class: 'card' }, [
        el('div', { class: 'card-title', text: 'Пока не хватает цитат' }),
        el('div', { class: 'muted', text: err.message }),
      ])
    );
  }
}

function renderQuizStage(sess) {
  const stage = document.getElementById('quiz-stage');
  if (!stage) return;
  revokeBlobs();
  clear(stage);

  if (sess.finished) {
    const card = el('div', { class: 'card' }, [
      el('div', {
        class: 'card-title',
        text: sess.mode === 'daily' ? '🎉 Цитата дня пройдена!' : '🏁 Раунд завершен!',
      }),
      el('div', { class: 'grid-emoji', text: sess.result_grid || '' }),
      el('div', {
        style: 'text-align:center;font-size:20px;font-weight:800;margin-bottom:12px',
        text: `Счет: ${sess.score} очк.`,
      }),
      el('button', {
        class: 'btn',
        text: '📤 Поделиться в чат',
        onClick: () => shareQuizResult(sess.session_id),
      }),
      el('div', { class: 'btn-row' }, [
        el('button', {
          class: 'btn secondary',
          text: '🎲 Сыграть в Пати',
          onClick: () => {
            state.quizMode = 'party_all';
            state.quizView = 'play';
            renderQuizTab();
          },
        }),
        el('button', {
          class: 'btn secondary',
          text: '🏆 Рейтинг дня',
          onClick: () => {
            state.quizView = 'board';
            renderQuizTab();
          },
        }),
      ]),
    ]);
    stage.appendChild(card);
    return;
  }

  const isParty = sess.mode !== 'daily';
  const hudRight = isParty
    ? `❤️ ${sess.lives} · ${sess.score} очк.`
    : `🔥 ${sess.streak} · ${sess.score} очк.`;

  const card = el('div', { class: 'card' });
  card.appendChild(
    el('div', { class: 'hud' }, [
      el('span', { text: `Вопрос ${sess.question_index + 1} из ${sess.total_questions}` }),
      el('span', { text: hudRight }),
    ])
  );

  const imgPlaceholder = el('div', { class: 'muted', text: 'Рендерим карточку...' });
  const img = el('img', { class: 'quote-img hidden', alt: 'Цитата чата' });
  const imgWrap = el('div', { class: 'quote-img-wrap' }, [imgPlaceholder, img]);
  card.appendChild(imgWrap);

  const revealSlot = el('div');
  card.appendChild(revealSlot);

  const grid = el('div', { class: 'options-grid' });
  const btnMap = new Map();
  const eliminatedIds = new Set();
  let answered = false;

  for (const opt of sess.options || []) {
    const btn = el(
      'button',
      {
        class: 'opt-btn',
        type: 'button',
        disabled: true,
        onClick: async () => {
          if (answered) return;
          answered = true;
          haptic('impact', 'medium');
          btnMap.forEach((b) => (b.disabled = true));
          hintBtn.disabled = true;

          try {
            const res = await apiJson('/api/v1/quiz/answer', {
              method: 'POST',
              body: {
                session_id: sess.session_id,
                question_index: sess.question_index,
                option_id: opt.id,
              },
            });
            haptic('notification', res.correct ? 'success' : 'error');
            const correctBtn = btnMap.get(res.correct_option_id);
            if (correctBtn) correctBtn.classList.add('correct');
            if (!res.correct) btn.classList.add('wrong');

            const rev = el('div', { class: `reveal ${res.correct ? 'ok' : 'bad'}` }, [
              el('div', {
                style: 'font-weight:700;margin-bottom:4px',
                text: res.correct
                  ? `✅ Верно! +${res.points_earned} очк.`
                  : `❌ Это был ${res.author_name}`,
              }),
              el('div', {
                class: 'muted',
                text: `${res.author_name}${res.message_date ? ` · ${res.message_date}` : ''}`,
              }),
            ]);
            if (res.message_link) {
              rev.appendChild(
                el('button', {
                  class: 'btn secondary',
                  style: 'margin-top:8px;padding:7px 10px;font-size:13px',
                  text: 'К сообщению в чате ↗',
                  onClick: () => tg?.openTelegramLink?.(res.message_link),
                })
              );
            }
            rev.appendChild(
              el('button', {
                class: 'btn',
                style: 'margin-top:8px',
                text: res.finished ? 'Посмотреть итоги ->' : 'Следующая цитата ->',
                onClick: () => {
                  const updated = res.finished
                    ? {
                        ...sess,
                        finished: true,
                        score: res.score,
                        streak: res.streak,
                        lives: res.lives,
                        result_grid: res.result_grid,
                      }
                    : {
                        ...sess,
                        ...res.next_question,
                        score: res.score,
                        streak: res.streak,
                        lives: res.lives,
                        result_grid: res.result_grid,
                        finished: false,
                      };
                  state.session = updated;
                  renderQuizStage(updated);
                },
              })
            );
            revealSlot.appendChild(rev);
          } catch (err) {
            answered = false;
            btnMap.forEach((b, id) => {
              if (!eliminatedIds.has(id)) b.disabled = false;
            });
            if (eliminatedIds.size === 0) hintBtn.disabled = false;
            showToast(err.message);
          }
        },
      },
      [
        el('span', { class: `avatar c${opt.color_idx}`, text: opt.initials }),
        el('span', { text: opt.name }),
      ]
    );
    btnMap.set(opt.id, btn);
    grid.appendChild(btn);
  }
  card.appendChild(grid);

  const hintBtn = el('button', {
    class: 'btn secondary',
    type: 'button',
    disabled: true,
    text: '💡 Подсказка 50/50 (-35 очк.)',
    onClick: async () => {
      hintBtn.disabled = true;
      haptic('impact', 'light');
      try {
        const res = await apiJson('/api/v1/quiz/hint', {
          method: 'POST',
          body: { session_id: sess.session_id, question_index: sess.question_index },
        });
        for (const id of res.eliminated_option_ids || []) {
          eliminatedIds.add(id);
          const b = btnMap.get(id);
          if (b) {
            b.disabled = true;
            b.classList.add('eliminated');
          }
        }
        showToast('Убраны 2 лишних варианта (-35 к очкам за этот вопрос).');
      } catch (err) {
        hintBtn.disabled = false;
        showToast(err.message);
      }
    },
  });
  card.appendChild(hintBtn);
  stage.appendChild(card);

  const loadCard = () => {
    loadAuthImage(
      sess.card_url,
      img,
      imgPlaceholder,
      () => {
        if (!answered) {
          btnMap.forEach((b, id) => {
            if (!eliminatedIds.has(id)) b.disabled = false;
          });
          if (eliminatedIds.size === 0) hintBtn.disabled = false;
        }
      },
      () => {
        const retry = el('button', {
          class: 'btn secondary',
          style: 'margin-top:8px',
          text: '🔄 Повторить загрузку карточки',
          onClick: () => {
            retry.remove();
            imgPlaceholder.textContent = 'Рендерим карточку...';
            loadCard();
          },
        });
        imgWrap.appendChild(retry);
      }
    );
  };
  loadCard();
}

async function shareQuizResult(sessionId) {
  haptic('impact', 'light');
  try {
    const res = await apiJson('/api/v1/quiz/share', {
      method: 'POST',
      body: { session_id: sessionId },
    });
    if (tg?.shareMessage) {
      tg.shareMessage(res.prepared_message_id);
    } else {
      showToast('Карточка готова (откройте в новом клиенте Telegram для shareMessage).');
    }
  } catch (err) {
    showToast(err.message);
  }
}

async function renderQuizLeaderboard(period) {
  const gen = ++state.viewGen;
  const stage = el('div', { id: 'quiz-stage' }, [
    el('div', { class: 'card muted', text: 'Загружаем рейтинг...' }),
  ]);
  const old = document.getElementById('quiz-stage');
  if (old) old.replaceWith(stage);
  else $content.appendChild(stage);

  try {
    const data = await apiJson(
      `/api/v1/quiz/leaderboard?chat_id=${state.chatId}&period=${encodeURIComponent(period)}`
    );
    if (gen !== state.viewGen) return;
    clear(stage);

    const pRow = el('div', { class: 'pills' });
    for (const [id, lbl] of [
      ['day', 'Сегодня'],
      ['week', '7 дней'],
      ['all', 'Все время'],
    ]) {
      pRow.appendChild(
        el('button', {
          class: `pill${period === id ? ' active' : ''}`,
          text: lbl,
          onClick: () => renderQuizLeaderboard(id),
        })
      );
    }
    stage.appendChild(pRow);

    const card = el('div', { class: 'card' }, [
      el('div', {
        class: 'card-title',
        text: `🏆 Лидеры викторины · Ваша серия: ${data.my_streak} дн.`,
      }),
    ]);

    if (!data.rows.length) {
      card.appendChild(el('div', { class: 'muted', text: 'За этот период еще никто не сыграл.' }));
    } else {
      for (const r of data.rows) {
        card.appendChild(
          el('div', { class: 'list-row' }, [
            el('span', { text: `${r.rank}. ${r.name}` }),
            el('span', {
              class: 'muted',
              text: `${r.score} очк. (${r.correct_count}/${r.total_count})${r.result_grid ? ` ${r.result_grid}` : ''}`,
            }),
          ])
        );
      }
    }
    stage.appendChild(card);
  } catch (err) {
    clear(stage);
    stage.appendChild(el('div', { class: 'card muted', text: err.message }));
  }
}

function renderQuizSettings() {
  const stage = el('div', { id: 'quiz-stage' });
  const old = document.getElementById('quiz-stage');
  if (old) old.replaceWith(stage);
  else $content.appendChild(stage);

  const card = el('div', { class: 'card' }, [
    el('div', { class: 'card-title', text: '⚙️ Настройки викторины' }),
  ]);

  const optOutBtn = el('button', {
    class: 'pill',
    text: state.optedOut ? 'Скрыты (включить)' : 'Участвуют (скрыть)',
    onClick: async () => {
      try {
        const res = await apiJson('/api/v1/quiz/optout', {
          method: 'POST',
          body: { chat_id: state.chatId, opted_out: !state.optedOut },
        });
        state.optedOut = res.opted_out;
        optOutBtn.textContent = state.optedOut ? 'Скрыты (включить)' : 'Участвуют (скрыть)';
        showToast(state.optedOut ? 'Ваши цитаты скрыты из игры.' : 'Вы снова в игре!');
      } catch (err) {
        showToast(err.message);
      }
    },
  });
  card.appendChild(
    el('div', { class: 'toggle-row' }, [
      el('div', {}, [
        el('div', { style: 'font-weight:600', text: 'Мои цитаты в игре' }),
        el('div', { class: 'muted', text: 'Можно также переключить командой /quiz_off' }),
      ]),
      optOutBtn,
    ])
  );

  if (state.isAdmin) {
    const profBtn = el('button', {
      class: 'pill',
      text: state.profanityFilter ? 'Вкл' : 'Выкл',
      onClick: async () => {
        try {
          const res = await apiJson('/api/v1/quiz/settings', {
            method: 'POST',
            body: { chat_id: state.chatId, quiz_profanity_filter: !state.profanityFilter },
          });
          state.profanityFilter = res.quiz_profanity_filter;
          profBtn.textContent = state.profanityFilter ? 'Вкл' : 'Выкл';
          showToast('Настройка фильтра мата сохранена.');
        } catch (err) {
          showToast(err.message);
        }
      },
    });
    card.appendChild(
      el('div', { class: 'toggle-row' }, [
        el('div', {}, [
          el('div', { style: 'font-weight:600', text: 'Фильтр мата (админ)' }),
          el('div', { class: 'muted', text: 'Исключать сообщения с матом из вопросов' }),
        ]),
        profBtn,
      ])
    );
  }

  card.appendChild(
    el('button', {
      class: 'btn secondary',
      style: 'margin-top:12px',
      text: '<- Вернуться к игре',
      onClick: () => {
        state.quizView = 'play';
        renderQuizTab();
      },
    })
  );
  stage.appendChild(card);
}

// ============================================================================
// TAB 2: STATS / WRAPPED
// ============================================================================
async function renderStatsTab() {
  clear($content);

  const pills = el('div', { class: 'pills' });
  for (const [id, lbl] of [
    ['today', 'Сегодня'],
    ['7d', '7 дней'],
    ['30d', '30 дней'],
    ['all', 'Все время'],
  ]) {
    pills.appendChild(
      el('button', {
        class: `pill${state.statsPeriod === id ? ' active' : ''}`,
        text: lbl,
        onClick: () => {
          haptic('impact', 'light');
          state.statsPeriod = id;
          renderStatsTab();
        },
      })
    );
  }
  $content.appendChild(pills);

  const body = el('div', {}, [el('div', { class: 'card muted', text: 'Загружаем статистику...' })]);
  $content.appendChild(body);

  try {
    const [overview, heatmap, me] = await Promise.all([
      apiJson(`/api/v1/stats/overview?chat_id=${state.chatId}&period=${state.statsPeriod}`),
      apiJson(`/api/v1/stats/heatmap?chat_id=${state.chatId}`),
      apiJson(`/api/v1/stats/me?chat_id=${state.chatId}`),
    ]);
    clear(body);

    // 1. Personal Card
    if (me.has_data) {
      const meCard = el('div', { class: 'card' }, [
        el('div', { class: 'card-title', text: '👤 Ваша карточка чата' }),
      ]);
      const ph = el('div', { class: 'muted', text: 'Собираем PNG-карточку...' });
      const img = el('img', { class: 'quote-img hidden', alt: 'Личная карточка' });
      meCard.appendChild(el('div', { class: 'quote-img-wrap' }, [ph, img]));
      loadAuthImage(me.card_url, img, ph);
      meCard.appendChild(
        el('button', {
          class: 'btn',
          text: '📤 Поделиться статистикой',
          onClick: async () => {
            try {
              const res = await apiJson('/api/v1/stats/me/share', {
                method: 'POST',
                body: { chat_id: state.chatId },
              });
              if (tg?.shareMessage) tg.shareMessage(res.prepared_message_id);
              else showToast('Карточка готова для отправки.');
            } catch (err) {
              showToast(err.message);
            }
          },
        })
      );
      body.appendChild(meCard);
    }

    // 2. KPI Summary
    const s = overview.summary;
    const kpiCard = el('div', { class: 'card' }, [
      el('div', { class: 'card-title', text: '📊 Сводка чата' }),
      el('div', { class: 'kpi-grid' }, [
        kpiBox(s.total_messages, 'Сообщений'),
        kpiBox(s.stickers, 'Стикеров'),
        kpiBox(s.photos, 'Фото'),
        kpiBox(s.gifs, 'GIF'),
        kpiBox(s.videos, 'Видео'),
        kpiBox(s.voices, 'Голосовых'),
      ]),
    ]);
    body.appendChild(kpiCard);

    // 3. Activity Heatmap (7x24)
    const hmCard = el('div', { class: 'card' }, [
      el('div', { class: 'card-title', text: `🔥 Активность по часам (${heatmap.timezone})` }),
    ]);
    const hmGrid = el('div', { class: 'heatmap' });
    const dayLabels = ['Пн', 'Вт', 'Ср', 'Чт', 'Пт', 'Сб', 'Вс'];
    const maxVal = Math.max(1, heatmap.max || 1);
    for (let d = 0; d < 7; d++) {
      hmGrid.appendChild(el('div', { class: 'hm-lbl', text: dayLabels[d] }));
      for (let h = 0; h < 24; h++) {
        const v = (heatmap.grid?.[d]?.[h] || 0) / maxVal;
        const opacity = v === 0 ? 0.08 : (0.18 + v * 0.82).toFixed(2);
        const cell = el('div', {
          class: 'hm-cell',
          title: `${dayLabels[d]} ${String(h).padStart(2, '0')}:00: ${heatmap.grid?.[d]?.[h] || 0}`,
        });
        cell.style.opacity = opacity;
        hmGrid.appendChild(cell);
      }
    }
    hmCard.appendChild(hmGrid);
    body.appendChild(hmCard);

    // 4. Top Members
    if (overview.top_members?.length) {
      const mCard = el('div', { class: 'card' }, [
        el('div', { class: 'card-title', text: '👥 Топ участников' }),
      ]);
      for (const m of overview.top_members) {
        mCard.appendChild(
          el('div', { class: 'list-row' }, [
            el('span', { text: `${m.rank}. ${m.name}` }),
            el('span', { class: 'muted', text: `${m.messages}` }),
          ])
        );
      }
      body.appendChild(mCard);
    }

    // 5. Top Words
    if (overview.top_words?.length) {
      const wCard = el('div', { class: 'card' }, [
        el('div', { class: 'card-title', text: '🔤 Частые слова' }),
        el(
          'div',
          { class: 'chips' },
          overview.top_words.map((w) => el('span', { class: 'chip', text: `${w.word} · ${w.count}` }))
        ),
      ]);
      body.appendChild(wCard);
    }

    // 6. Reputation Top
    if (overview.reputation_top?.length) {
      const rCard = el('div', { class: 'card' }, [
        el('div', { class: 'card-title', text: '👍 Топ репутации' }),
      ]);
      for (const r of overview.reputation_top) {
        rCard.appendChild(
          el('div', { class: 'list-row' }, [
            el('span', { text: `${r.rank}. ${r.name}` }),
            el('span', { class: 'muted', text: `+${r.balance}` }),
          ])
        );
      }
      body.appendChild(rCard);
    }

    // 7. Category Word Rankings (#14)
    const catCard = el('div', { class: 'card' });
    const catList = el('div', { class: 'muted', text: 'Загрузка...' });
    let activeCat = 'slang';
    const loadCat = async (cat) => {
      activeCat = cat;
      clear(catList);
      catList.appendChild(el('div', { class: 'muted', text: 'Загрузка...' }));
      try {
        const res = await apiJson(
          `/api/v1/stats/categories?chat_id=${state.chatId}&category=${encodeURIComponent(cat)}&period=${encodeURIComponent(state.statsPeriod === 'today' ? '7d' : state.statsPeriod)}`
        );
        clear(catList);
        if (!res.leaders?.length) {
          catList.appendChild(el('div', { class: 'muted', text: 'Пока нет совпадений за период.' }));
        } else {
          for (const row of res.leaders) {
            catList.appendChild(
              el('div', { class: 'list-row' }, [
                el('span', { text: `${row.rank}. ${row.name}` }),
                el('span', { class: 'muted', text: String(row.count) }),
              ])
            );
          }
        }
      } catch (e) {
        clear(catList);
        catList.appendChild(el('div', { class: 'muted', text: e.message }));
      }
    };
    const catBtns = [
      ['slang', '⚡ Сленг'],
      ['mat', '🤬 Мат'],
      ['toxic', '☣️ Токсик'],
    ].map(([id, label]) =>
      el('button', {
        class: id === activeCat ? 'pill active' : 'pill',
        type: 'button',
        text: label,
        onClick: (ev) => {
          haptic('impact', 'light');
          for (const b of ev.currentTarget.parentElement.children) b.classList.remove('active');
          ev.currentTarget.classList.add('active');
          loadCat(id);
        },
      })
    );
    catCard.appendChild(el('div', { class: 'card-title', text: '🏷 Рейтинги категорий' }));
    catCard.appendChild(el('div', { class: 'pills' }, catBtns));
    catCard.appendChild(catList);
    body.appendChild(catCard);
    loadCat(activeCat);

    // 8. Gold Pool Search & Share (per-chat stickerpack quotes)
    const goldCard = el('div', { class: 'card' });
    const goldInput = el('input', {
      type: 'search',
      placeholder: 'Поиск по цитатам чата...',
      maxlength: '80',
      style: 'width:100%;padding:8px 10px;border-radius:10px;border:1px solid rgba(148,163,184,0.3);background:transparent;color:inherit;margin-bottom:8px;',
    });
    const goldList = el('div');
    const runGoldSearch = async () => {
      clear(goldList);
      goldList.appendChild(el('div', { class: 'muted', text: 'Поиск...' }));
      try {
        const res = await apiJson(
          `/api/v1/quotes/search?chat_id=${state.chatId}&q=${encodeURIComponent(goldInput.value.trim())}`
        );
        clear(goldList);
        if (!res.items?.length) {
          goldList.appendChild(el('div', { class: 'muted', text: 'В Золотом фонде чата ничего не найдено.' }));
          return;
        }
        for (const item of res.items) {
          const shareBtn = el('button', {
            class: 'pill',
            type: 'button',
            text: '📤 В чат',
            onClick: async () => {
              haptic('impact', 'light');
              try {
                const sh = await apiJson('/api/v1/quotes/share', {
                  method: 'POST',
                  body: { chat_id: state.chatId, sticker_file_id: item.sticker_file_id },
                });
                if (tg?.shareMessage && sh.prepared_message_id) {
                  tg.shareMessage(sh.prepared_message_id, (ok) => {
                    if (ok) showToast('Стикер отправлен!');
                  });
                } else {
                  showToast('Откройте приложение в Telegram, чтобы отправить стикер.');
                }
              } catch (e) {
                showToast(e.message);
              }
            },
          });
          goldList.appendChild(
            el('div', { class: 'list-row' }, [
              el('span', { text: `${item.emoji || '💬'} ${item.author}: ${item.text || '(стикер)'}` }),
              shareBtn,
            ])
          );
        }
      } catch (e) {
        clear(goldList);
        goldList.appendChild(el('div', { class: 'muted', text: e.message }));
      }
    };
    const searchBtn = el('button', {
      class: 'btn',
      type: 'button',
      text: '🔍 Найти в Золотом фонде',
      onClick: () => {
        haptic('impact', 'light');
        runGoldSearch();
      },
    });
    goldCard.appendChild(el('div', { class: 'card-title', text: '🏆 Золотой фонд чата' }));
    goldCard.appendChild(goldInput);
    goldCard.appendChild(searchBtn);
    goldCard.appendChild(goldList);
    body.appendChild(goldCard);
  } catch (err) {
    clear(body);
    body.appendChild(el('div', { class: 'card muted', text: err.message }));
  }
}

function kpiBox(val, lbl) {
  return el('div', { class: 'kpi' }, [
    el('div', { class: 'kpi-val', text: String(val ?? 0) }),
    el('div', { class: 'kpi-lbl', text: lbl }),
  ]);
}

document.getElementById('tab-quiz').addEventListener('click', () => {
  haptic('impact', 'light');
  state.activeTab = 'quiz';
  state.quizView = 'play';
  syncTabs();
  renderActiveTab();
});

document.getElementById('tab-stats').addEventListener('click', () => {
  haptic('impact', 'light');
  state.activeTab = 'stats';
  syncTabs();
  renderActiveTab();
});

$btnSettings.addEventListener('click', () => {
  haptic('impact', 'light');
  state.activeTab = 'quiz';
  state.quizView = state.quizView === 'settings' ? 'play' : 'settings';
  syncTabs();
  renderQuizTab();
});

bootstrap();
