export interface ServiceResources {
  containers: { id: string; name: string; image: string; state: string; ports: string }[]
  dockerError?: string
  environments: { file: string; keys: string[] }[]
  envError?: string
  processes: { pid: number; memoryMB: number; cpu: number | null }[]
}
