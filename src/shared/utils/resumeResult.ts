export interface ResumeResult {
  resumed: number
  blocked: number
  failed?: number
}
export function showResumeResult(
  { resumed, blocked, failed = 0 }: ResumeResult,
  t: (key: string, values?: Record<string, unknown>) => string,
  message: Record<'success' | 'info' | 'error' | 'warning', (text: string) => void>,
) {
  if (!resumed && !blocked && !failed) return message.info(t('task.no-paused-tasks'))
  const text = t('task.resume-result', { resumed, blocked, failed })
  if (failed && !resumed) return message.error(text)
  if (blocked || failed) return message.warning(text)
  message.success(text)
}
