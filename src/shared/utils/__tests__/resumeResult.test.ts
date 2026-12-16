import { it, vi, expect } from 'vitest'
import { showResumeResult } from '../resumeResult'

it('never announces success when all tasks are blocked', () => {
  const message = { success: vi.fn(), warning: vi.fn(), info: vi.fn(), error: vi.fn() }
  const translate = vi.fn((key: string) => key)
  showResumeResult({ resumed: 0, blocked: 2 }, translate, message)
  expect(message.success).not.toHaveBeenCalled()
  expect(message.warning).toHaveBeenCalledWith('task.resume-result')
  expect(translate).toHaveBeenCalledWith('task.resume-result', { resumed: 0, blocked: 2, failed: 0 })
})
