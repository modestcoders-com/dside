<script setup lang="ts">
import { computed, onBeforeUnmount, ref } from "vue";
import Icon from "../Icon.vue";
import MarkdownText from "./MarkdownText.vue";
import { t } from "../../i18n";
import { settings } from "../../stores/settings";
import { activeSessionId } from "../../stores/sessions";
import { openFileHistory } from "../../stores/workArea";
import { resolveWorkspacePath } from "../../composables/useFollow";
import { resumesBySession, retryTurn } from "../../composables/useEngine";
import { callLine, entriesByMessage, tallyTools, type Entry } from "../../lib/toolGroups";
import type { ChatMessage, ToolActivity } from "../../types";

const props = defineProps<{
  messages: ChatMessage[];
  hasOlder?: boolean;
  loadingOlder?: boolean;
}>();

const emit = defineEmits<{ loadOlder: [] }>();

/** The compressed summary of the open session, if it has been compressed. */
const resume = computed(() => resumesBySession[activeSessionId.value] ?? null);

/**
 * Tool rows open on demand. The chip alone says "bash ran" — which is exactly what makes
 * someone suspicious. The command and its output belong behind one click, and so does the
 * reason it ran without asking.
 */
const open = ref<Record<string, boolean>>({});

function isOpen(id: string): boolean {
  return open.value[id] === true;
}

function toggle(id: string): void {
  open.value[id] = !open.value[id];
}

/**
 * Consecutive calls of the same tool become one row (see `lib/toolGroups.ts` for the rule).
 * Memoised per message id: recomputing on every streaming delta would walk every part again,
 * and a streaming answer re-renders many times a second.
 *
 * Every message gets entries — user ones too. An earlier version memoised only assistant rows
 * and left every request as an empty bubble: present, clickable and invisible.
 */
const entriesCache = computed(() => entriesByMessage(props.messages));

function entriesFor(message: ChatMessage): Entry[] {
  return entriesCache.value.get(message.id) ?? [];
}

/** How a group went, in the words a single chip uses for one call. */
function groupSummary(tools: ToolActivity[]): string {
  const { done, failed, running } = tallyTools(tools);
  const parts: string[] = [];
  if (done > 0) parts.push(t("message.groupDone", { count: done }));
  if (failed > 0) parts.push(t("message.groupFailed", { count: failed }));
  if (running > 0) parts.push(t("message.groupRunning", { count: running }));
  return parts.join(" · ");
}

function groupMs(tools: ToolActivity[]): number {
  return tallyTools(tools).totalMs;
}

const groupOpen = ref<Record<string, boolean>>({});

function isGroupOpen(key: string): boolean {
  return groupOpen.value[key] === true;
}

function toggleGroup(key: string): void {
  groupOpen.value[key] = !groupOpen.value[key];
}

/**
 * Reasoning stays collapsed while it is being produced. Watching it grow is what made the
 * whole panel stutter: every chunk re-laid out a block that was already scrolled anyway.
 * Once the turn is over it can be opened like a normal disclosure.
 */
function keepClosed(event: Event, streaming?: boolean): void {
  const element = event.target as HTMLDetailsElement;
  if (streaming && element.open) element.open = false;
}

/** Opens the file tab with the snapshot history for a write/edit tool call. */
function showChange(tool: { name: string; arguments?: string }): void {
  if (!tool.arguments) return;
  try {
    const args = JSON.parse(tool.arguments) as { path?: unknown };
    if (typeof args.path !== "string" || !args.path.trim()) return;
    openFileHistory(resolveWorkspacePath(args.path));
  } catch {
    // The model can emit invalid JSON; there is nothing to open then.
  }
}

function retryMessage(id: string): void {
  void retryTurn(id);
}

/**
 * Copies the answer as markdown, exactly as the model wrote it. `message.text` is the
 * joined source, not the rendered HTML, so code fences and tables survive the copy.
 */
const copiedId = ref<string | null>(null);
const failedId = ref<string | null>(null);
let copyTimer: number | undefined;

function copyLabel(id: string): string {
  if (copiedId.value === id) return t("message.copied");
  if (failedId.value === id) return t("message.copyFailed");
  return t("message.copyMarkdown");
}

/** Older webviews lack the async clipboard; the selection fallback still copies on a click. */
function copyWithSelection(text: string): boolean {
  const area = document.createElement("textarea");
  area.value = text;
  area.setAttribute("readonly", "");
  area.style.position = "fixed";
  area.style.top = "-1000px";
  area.style.opacity = "0";
  document.body.append(area);
  area.select();
  let copied = false;
  try {
    copied = document.execCommand("copy");
  } finally {
    area.remove();
  }
  return copied;
}

/**
 * The raw answer. `parts` is the timeline the list already has; `text` is the joined
 * fallback for messages loaded before parts existed. Using both means the action is not
 * tied to whichever field happens to be filled for an older turn.
 */
function messageMarkdown(message: ChatMessage): string {
  const fromParts = (message.parts ?? [])
    .filter((part) => part.kind === "text")
    .map((part) => part.text)
    .join("\n\n")
    .trim();
  return fromParts || message.text.trim();
}

function hasMarkdown(message: ChatMessage): boolean {
  return message.role === "assistant" && messageMarkdown(message).length > 0;
}

async function copyMessage(message: ChatMessage): Promise<void> {
  const text = messageMarkdown(message);
  if (!text) return;
  try {
    if (navigator.clipboard?.writeText) await navigator.clipboard.writeText(text);
    else if (!copyWithSelection(text)) throw new Error("copy failed");
    copiedId.value = message.id;
    failedId.value = null;
  } catch {
    if (copyWithSelection(text)) {
      copiedId.value = message.id;
      failedId.value = null;
    } else {
      copiedId.value = null;
      failedId.value = message.id;
    }
  }
  if (copyTimer !== undefined) window.clearTimeout(copyTimer);
  copyTimer = window.setTimeout(() => {
    copiedId.value = null;
    failedId.value = null;
  }, 1800);
}

onBeforeUnmount(() => {
  if (copyTimer !== undefined) window.clearTimeout(copyTimer);
});
</script>

<template>
  <div class="messages">
    <button
      v-if="hasOlder"
      class="load-older"
      type="button"
      :disabled="loadingOlder"
      @click="emit('loadOlder')"
    >
      <Icon :name="loadingOlder ? 'reload' : 'chevron-up'" :size="13" />
      <span>{{ loadingOlder ? t("message.loadingOlder") : t("message.loadOlder") }}</span>
    </button>

    <details v-if="resume" class="resume">
      <summary>
        <Icon name="clock" :size="13" />
        <span class="resume-title">{{ t("resume.title") }}</span>
        <span class="resume-hint">{{ t("resume.hint") }}</span>
      </summary>
      <div class="resume-body">{{ resume.summary }}</div>
    </details>

    <div
      v-for="message in messages"
      :key="message.id"
      class="row"
      :class="message.role"
      :data-message-id="message.id"
    >
      <div class="bubble">
        <!-- The answer as a timeline: what was said and what was run, in that order. -->
        <template v-for="entry in entriesFor(message)" :key="entry.key">
          <template v-if="entry.kind === 'part'">
            <details
              v-if="entry.part.kind === 'reasoning'"
              class="reasoning"
              :class="{ live: message.streaming }"
              @toggle="keepClosed($event, message.streaming)"
            >
              <summary>
                <span>{{ t("message.reasoning") }}</span>
                <span class="reasoning-count">
                  {{ entry.part.text.length.toLocaleString() }} {{ t("message.characters") }}
                </span>
              </summary>
              <div class="reasoning-body">{{ entry.part.text }}</div>
            </details>

            <img
              v-else-if="entry.part.kind === 'image' && entry.part.preview"
              class="attachment"
              :src="entry.part.preview"
              :alt="entry.part.name"
              :title="entry.part.name"
            />

            <!-- A picture without a stored preview still says which file it was. -->
            <div v-else-if="entry.part.kind === 'image'" class="attachment-name">
              {{ entry.part.name }}
            </div>

            <MarkdownText
              v-else-if="entry.part.kind === 'text'"
              :text="entry.part.text"
              :user="message.role === 'user'"
              :streaming="message.streaming"
              :tooltip="message.role === 'user' ? undefined : t('message.raw')"
            />

            <template v-else-if="entry.part.kind === 'tool'">
              <button
                class="tool"
                :class="{
                  error: entry.part.tool.isError,
                  running: entry.part.tool.running,
                  cancelled: entry.part.tool.cancelled,
                }"
                type="button"
                @click="toggle(entry.part.tool.id)"
              >
                <Icon :name="isOpen(entry.part.tool.id) ? 'chevron-down' : 'chevron-right'" :size="12" />
                <Icon
                  :name="
                    entry.part.tool.running
                      ? 'reload'
                      : entry.part.tool.cancelled || entry.part.tool.isError
                        ? 'x'
                        : 'check'
                  "
                  :size="12"
                />
                <span class="tool-name">{{ entry.part.tool.name }}</span>
                <span class="tool-state">
                  {{
                    entry.part.tool.running
                      ? t("engine.running")
                      : entry.part.tool.cancelled
                        ? t("engine.cancelled")
                        : entry.part.tool.isError
                          ? t("engine.failed")
                          : t("engine.done")
                  }}
                </span>
                <span v-if="entry.part.tool.durationMs" class="tool-time">
                  {{ entry.part.tool.durationMs }}ms
                </span>
              </button>

              <div v-if="isOpen(entry.part.tool.id)" class="tool-detail">
                <div v-if="entry.part.tool.arguments" class="tool-command">
                  {{ entry.part.tool.arguments }}
                </div>
                <pre v-if="entry.part.tool.output" class="tool-output">{{ entry.part.tool.output }}</pre>
                <img
                  v-if="entry.part.tool.image"
                  class="tool-image"
                  :src="entry.part.tool.image"
                  :alt="t('message.screenshotAlt')"
                />
                <button
                  v-if="
                    (entry.part.tool.name === 'write' || entry.part.tool.name === 'edit') &&
                    !entry.part.tool.isError &&
                    entry.part.tool.arguments
                  "
                  class="tool-diff"
                  type="button"
                  @click="showChange(entry.part.tool)"
                >
                  <Icon name="clock" :size="13" />
                  <span>{{ t("viewFile.history") }}</span>
                </button>
                <p v-if="settings.permission === 'full'" class="tool-note">
                  {{ t("message.autoApproved") }}
                </p>
              </div>
            </template>
          </template>

          <!-- What was said while working, before the answer: kept, collapsed. The user reads the
               result first and opens this only when he wants to see how it was reached. -->
          <details v-else-if="entry.kind === 'narration'" class="narration">
            <summary>
              <Icon name="chevron-right" :size="11" />
              <span>{{ t("message.worklog", { count: entry.texts.length }) }}</span>
            </summary>
            <div class="narration-body">
              <p v-for="(text, index) in entry.texts" :key="index">{{ text }}</p>
            </div>
          </details>

          <!-- Several calls of one tool in a row: one row, the calls inside it. -->
          <template v-else>
            <button
              class="tool tool-group"
              :class="{ error: entry.tools.some((tool) => tool.isError) }"
              type="button"
              @click="toggleGroup(entry.key)"
            >
              <Icon :name="isGroupOpen(entry.key) ? 'chevron-down' : 'chevron-right'" :size="12" />
              <Icon
                :name="
                  entry.tools.some((tool) => tool.running)
                    ? 'reload'
                    : entry.tools.some((tool) => tool.isError || tool.cancelled)
                      ? 'x'
                      : 'check'
                "
                :size="12"
              />
              <span class="tool-name">{{ entry.name }} ×{{ entry.tools.length }}</span>
              <span class="tool-state">{{ groupSummary(entry.tools) }}</span>
              <span v-if="groupMs(entry.tools)" class="tool-time">{{ groupMs(entry.tools) }}ms</span>
            </button>

            <ol v-if="isGroupOpen(entry.key)" class="tool-group-list">
              <li
                v-for="(tool, position) in entry.tools"
                :key="tool.id"
                class="tool-group-item"
                :class="{
                  failed: tool.isError,
                  cancelled: tool.cancelled,
                  running: tool.running,
                  open: isOpen(tool.id),
                }"
              >
                <button class="tool-group-line" type="button" @click="toggle(tool.id)">
                  <span class="tool-group-index">{{ position + 1 }}</span>
                  <Icon
                    :name="
                      tool.running ? 'reload' : tool.cancelled || tool.isError ? 'x' : 'check'
                    "
                    :size="11"
                  />
                  <code class="tool-group-call">{{ callLine(tool) || tool.name }}</code>
                  <span v-if="tool.durationMs" class="tool-time">{{ tool.durationMs }}ms</span>
                </button>

                <div v-if="isOpen(tool.id)" class="tool-detail">
                  <div v-if="tool.arguments" class="tool-command">{{ tool.arguments }}</div>
                  <pre v-if="tool.output" class="tool-output">{{ tool.output }}</pre>
                  <img
                    v-if="tool.image"
                    class="tool-image"
                    :src="tool.image"
                    :alt="t('message.screenshotAlt')"
                  />
                  <button
                    v-if="
                      (tool.name === 'write' || tool.name === 'edit') &&
                      !tool.isError &&
                      tool.arguments
                    "
                    class="tool-diff"
                    type="button"
                    @click="showChange(tool)"
                  >
                    <Icon name="clock" :size="13" />
                    <span>{{ t("viewFile.history") }}</span>
                  </button>
                </div>
              </li>
            </ol>
          </template>
        </template>

        <div
          v-if="!message.streaming && hasMarkdown(message)"
          class="message-actions"
        >
          <button
            class="copy"
            :class="{ copied: copiedId === message.id, failed: failedId === message.id }"
            type="button"
            :title="copyLabel(message.id)"
            :aria-label="copyLabel(message.id)"
            @click="copyMessage(message)"
          >
            <Icon
              :name="copiedId === message.id ? 'check' : failedId === message.id ? 'x' : 'copy'"
              :size="13"
            />
            <span class="sr-only" aria-live="polite">{{ copyLabel(message.id) }}</span>
          </button>
        </div>

        <div v-if="message.streaming && !(message.parts ?? []).length" class="pending">
          <span class="dot"></span><span class="dot"></span><span class="dot"></span>
        </div>

        <!-- The app's own note, not the model's words: something in the answer is not backed by
             anything this turn saw. Muted, not red — it is information about a claim, not a
             failure of the turn. -->
        <p v-if="message.notice" class="notice">
          <Icon name="unproven" :size="12" />
          <span>{{ message.notice }}</span>
        </p>

        <div v-if="message.error" class="error">
          <span class="error-text">{{ message.error }}</span>
          <button class="retry" type="button" @click="retryMessage(message.id)">
            {{ t("engine.retry") }}
          </button>
        </div>
      </div>
    </div>
  </div>
</template>

<style scoped>
.messages {
  display: flex;
  flex-direction: column;
  padding: 20px 6px;
}

/* Reads backwards through a long thread, one page at a time. Quiet on purpose: it sits above
   the conversation and should not compete with it. */
.load-older {
  display: flex;
  align-items: center;
  justify-content: center;
  gap: 7px;
  align-self: center;
  margin: 0 0 14px;
  padding: 5px 12px;
  border: 1px solid var(--border);
  border-radius: 999px;
  background: var(--bg-panel);
  color: var(--text-muted);
  font-size: 11.5px;
}

.load-older:hover:not(:disabled) {
  border-color: var(--border-strong);
  color: var(--text);
}

.load-older:disabled {
  cursor: default;
  opacity: 0.7;
}

.load-older:disabled .icon {
  animation: spin 1.1s linear infinite;
}

@keyframes spin {
  to {
    transform: rotate(360deg);
  }
}

/* The compressed past of the conversation, one click away. It sits above the live timeline
   rather than replacing it: the recent turns are still the context that matters. */
.resume {
  position: sticky;
  top: 0;
  z-index: 5;
  margin: 0 0 14px;
  padding: 10px 12px;
  border: 1px solid var(--border);
  border-radius: var(--radius);
  background: var(--bg-panel);
  color: var(--text);
}

.resume summary {
  display: flex;
  align-items: center;
  gap: 8px;
  cursor: pointer;
  color: var(--text-strong);
  font-size: 12px;
}

.resume-title {
  font-weight: 600;
}

.resume-hint {
  color: var(--text-muted);
  font-size: 11px;
}

.resume-body {
  margin-top: 8px;
  max-height: 220px;
  overflow-y: auto;
  color: var(--text);
  font-size: 12px;
  line-height: 1.55;
  white-space: pre-wrap;
}

.row {
  display: flex;
  align-items: flex-start;
  min-width: 0;
}

.row.user {
  justify-content: flex-end;
}

/* A whole conversation is easier to read in one column, and a question is never as long as
   an answer: the assistant gets the column, the user 75% of it. */
.bubble {
  width: 100%;
  min-width: 0;
  margin-top: 10px;
}

.row.user .bubble {
  max-width: 70%;
}

.pending {
  display: flex;
  gap: 4px;
  padding: 6px 0;
}

.reasoning {
  margin-bottom: 10px;
  padding: 8px 12px;
  border-left: 2px solid var(--border-strong);
  border-radius: var(--radius-sm);
  background: var(--bg-panel);
}

.reasoning summary {
  cursor: pointer;
  color: var(--text-muted);
  font-size: 11px;
  font-weight: 700;
  letter-spacing: 0.5px;
  text-transform: uppercase;
  user-select: none;
}

.reasoning.live summary {
  cursor: default;
}

.reasoning-count {
  margin-left: 8px;
  font-weight: 500;
  letter-spacing: 0;
  text-transform: none;
  opacity: 0.75;
}

.reasoning-body {
  margin-top: 8px;
  color: var(--text-muted);
  font-size: max(11px, calc(var(--reading-font-size) - 2px));
  font-style: italic;
  line-height: 1.55;
  white-space: pre-wrap;
  max-height: 340px;
  overflow-y: auto;
}

.dot {
  width: 6px;
  height: 6px;
  border-radius: 50%;
  background: var(--text-muted);
  animation: pulse 1.2s infinite ease-in-out;
}

.dot:nth-child(2) {
  animation-delay: 0.15s;
}

.dot:nth-child(3) {
  animation-delay: 0.3s;
}

@keyframes pulse {
  0%,
  100% {
    opacity: 0.25;
  }
  50% {
    opacity: 1;
  }
}

.attachment-name {
  margin: 0 0 8px;
  color: var(--text-muted);
  font-size: 11.5px;
}

.attachment {
  display: block;
  max-width: min(420px, 100%);
  max-height: 320px;
  margin: 0 0 8px;
  border: 1px solid var(--border-strong);
  border-radius: var(--radius);
  object-fit: contain;
}

.tool-detail {
  margin-top: 6px;
  padding: 8px 10px;
  border: 1px solid var(--border);
  border-left: 2px solid var(--accent);
  border-radius: var(--radius-sm);
  background: var(--bg);
  align-items: end;
}

.tool-command {
  color: var(--text);
  font-family: var(--mono);
  font-size: 11.5px;
  word-break: break-word;
}

.tool-output {
  margin: 6px 0 0;
  max-height: 260px;
  overflow: auto;
  color: var(--text-muted);
  font-family: var(--mono);
  font-size: 11.5px;
  line-height: 1.45;
  white-space: pre-wrap;
  word-break: break-word;
}

.tool-image {
  display: block;
  max-width: 100%;
  margin-top: 8px;
  border: 1px solid var(--border);
  border-radius: var(--radius-sm);
}

.tool-note {
  margin: 8px 0 0;
  color: var(--text-muted);
  font-size: 11px;
}

.tool-diff {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  margin-top: 8px;
  padding: 3px 8px;
  border: 1px solid var(--border);
  border-radius: var(--radius-sm);
  background: transparent;
  color: var(--text);
  font-size: 11px;
}

.tool-diff:hover {
  background: var(--bg-hover);
}

/* The answer's action row: one place for the copy (and later the thumbs). */
.message-actions {
  display: flex;
  justify-content: flex-end;
  margin-top: 3px;
}

.copy {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 24px;
  height: 24px;
  padding: 0;
  border: 1px solid transparent;
  border-radius: var(--radius-sm);
  background: transparent;
  color: var(--text-muted);
  line-height: 1.4;
  opacity: 0.55;
  cursor: pointer;
}

.copy:hover,
.copy:focus-visible {
  border-color: var(--border);
  background: var(--bg-hover);
  color: var(--text);
  opacity: 1;
}

.copy.copied {
  color: var(--accent);
  opacity: 1;
}

.copy.failed {
  color: var(--danger);
  opacity: 1;
}

.sr-only {
  position: absolute;
  width: 1px;
  height: 1px;
  padding: 0;
  margin: -1px;
  overflow: hidden;
  clip: rect(0, 0, 0, 0);
  white-space: nowrap;
  border: 0;
}

.tool {
  display: flex;
  align-items: center;
  gap: 8px;
  /* Full width, so the row reads as a row: icons left, what it did at the right end. */
  width: 100%;
  margin-top: 10px;
  padding: 5px 9px;
  border: 1px solid var(--border);
  border-radius: var(--radius-sm);
  background: var(--bg-panel);
  color: var(--text-muted);
  font-family: inherit;
  font-size: 12px;
  cursor: pointer;
}

.tool:hover {
  border-color: var(--border-strong);
  color: var(--text);
}

.tool.running {
  color: var(--accent);
}

.tool.error {
  color: var(--danger);
  border-color: var(--danger);
}

.tool.cancelled {
  color: var(--text-muted);
}

/* Name, state and duration sit at the right end of the row; the two icons stay left. */
.tool-name {
  margin-left: auto;
  color: var(--text);
  font-family: var(--mono);
}

.tool-time {
  opacity: 0.6;
}

/* The working commentary, folded away: present for the reader who wants it, invisible for the
   one who only wants the result. Muted, small, one line when closed. */
.narration {
  margin: 10px 0 0;
  border-left: 2px solid var(--border);
  padding-left: 9px;
}

.narration > summary {
  display: flex;
  align-items: center;
  gap: 5px;
  cursor: pointer;
  color: var(--text-muted);
  font-size: 11.5px;
  user-select: none;
  list-style: none;
}

.narration > summary::-webkit-details-marker {
  display: none;
}

.narration[open] > summary .icon {
  transform: rotate(90deg);
}

.narration > summary .icon {
  transition: transform 120ms ease;
}

.narration-body {
  margin-top: 6px;
  color: var(--text-muted);
  font-size: 11.5px;
  line-height: 1.55;
}

.narration-body p {
  margin: 0 0 6px;
}

/* A claim the app could not back. Muted and small: it belongs to the answer, not to the turn's
   outcome, and it must not look like something the reader has to fix. */
.notice {
  display: flex;
  align-items: flex-start;
  gap: 6px;
  margin: 10px 0 0;
  padding: 6px 9px;
  border-left: 2px solid var(--warning, var(--accent));
  background: var(--bg-panel);
  color: var(--text-muted);
  font-size: 11.5px;
  line-height: 1.5;
}

.notice .icon {
  flex: none;
  margin-top: 2px;
}

/* A group: same row as one call, with the count where the duration sits. */
.tool-group .tool-name {
  font-variant-numeric: tabular-nums;
}

.tool-group .tool-state {
  color: var(--text-muted);
}

/* The calls inside a group. A hairline between entries and one step of indent is all it
   takes to read them as a list; alternating shading would be a second signal for the same
   thing and made the rows look like a table. */
.tool-group-list {
  margin: 4px 0 0;
  padding: 0 0 0 14px;
  border-left: 2px solid var(--border);
  list-style: none;
}

.tool-group-item {
  border-top: 1px solid var(--border);
}

.tool-group-item:first-child {
  border-top: 0;
}

.tool-group-line {
  display: flex;
  align-items: center;
  gap: 7px;
  width: 100%;
  padding: 4px 4px;
  border: 0;
  border-radius: var(--radius-sm);
  background: transparent;
  color: var(--text-muted);
  font: inherit;
  font-size: 11.5px;
  text-align: left;
  cursor: pointer;
}

.tool-group-line:hover {
  background: var(--bg-hover);
  color: var(--text);
}

.tool-group-item.failed > .tool-group-line {
  color: var(--danger);
}

.tool-group-item.open > .tool-group-line {
  color: var(--text-strong);
}

.tool-group-index {
  min-width: 1.6em;
  color: var(--text-muted);
  font-variant-numeric: tabular-nums;
  opacity: 0.65;
}

.tool-group-call {
  flex: 1;
  min-width: 0;
  overflow: hidden;
  color: inherit;
  font-family: var(--mono);
  text-overflow: ellipsis;
  white-space: nowrap;
}

.tool-group-item .tool-detail {
  margin: 0 0 6px 22px;
}

.error {
  display: flex;
  align-items: flex-start;
  gap: 10px;
  margin-top: 10px;
  padding: 8px 10px;
  border-left: 2px solid var(--danger);
  background: var(--bg-panel);
  color: var(--danger);
  font-size: 12px;
  white-space: pre-wrap;
}

.error-text {
  flex: 1;
  min-width: 0;
}

.retry {
  flex: none;
  height: 24px;
  padding: 0 9px;
  border: 1px solid var(--danger);
  border-radius: var(--radius-sm);
  background: transparent;
  color: var(--danger);
  font-size: 11px;
  white-space: nowrap;
}

.retry:hover {
  background: var(--bg-hover);
}
</style>
