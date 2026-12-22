import { useCallback, useState } from 'react'
import { errorMessage } from '../format'
import { api } from '../ipc'

export function useReveal() {
  const [error, setError] = useState<string | null>(null)

  const reveal = useCallback(async (path: string) => {
    try {
      await api.revealPath(path)
    } catch (caught) {
      setError(errorMessage(caught))
    }
  }, [])

  return { reveal, error }
}
