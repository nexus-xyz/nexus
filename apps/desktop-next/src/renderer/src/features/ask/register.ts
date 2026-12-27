import { surface } from '@/models/surface'
import { noteShown } from './shown'

if (surface === 'app' && typeof window !== 'undefined') noteShown()
