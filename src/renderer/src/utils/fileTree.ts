export interface FileNode {
    name: string
    path: string
    isDir: boolean
    children: FileNode[]
}

export interface TreeRow {
    key: string
    kind: 'dir' | 'file'
    name: string
    fullPath: string
    depth: number
    count?: number
}

export function buildTree(paths: string[]): FileNode[] {
    const root: FileNode = { name: '', path: '', isDir: true, children: [] }
    for (const path of paths) {
        if (path.includes(' → ')) {
            root.children.push({ name: path, path, isDir: false, children: [] })
            continue
        }
        // A trailing slash marks a folder listed as one entry (an ignored folder or nested repo): it stays a leaf.
        const parts = path.replace(/\/$/, '').split('/')
        let node = root
        for (let i = 0; i < parts.length - 1; i++) {
            const dirPath = parts.slice(0, i + 1).join('/')
            let child = node.children.find(c => c.isDir && c.path === dirPath)
            if (!child) {
                child = { name: parts[i], path: dirPath, isDir: true, children: [] }
                node.children.push(child)
            }
            node = child
        }
        const leafName = parts[parts.length - 1]
        node.children.push({
            name: path.endsWith('/') ? `${leafName}/` : leafName,
            path,
            isDir: false,
            children: [],
        })
    }
    sortNodes(root.children)
    return root.children
}

function sortNodes(nodes: FileNode[]) {
    nodes.sort((a, b) => {
        const aIsFolder = a.isDir || a.path.endsWith('/')
        const bIsFolder = b.isDir || b.path.endsWith('/')
        if (aIsFolder !== bIsFolder) return aIsFolder ? -1 : 1
        return a.name.localeCompare(b.name, undefined, { sensitivity: 'base' })
    })
    for (const node of nodes) if (node.isDir) sortNodes(node.children)
}

export function flattenTree(nodes: FileNode[], collapsed: ReadonlySet<string>, keyPrefix = '', depth = 0): TreeRow[] {
    const rows: TreeRow[] = []
    for (const node of nodes) {
        if (node.isDir) {
            rows.push({
                key: `${keyPrefix}dir:${node.path}`,
                kind: 'dir',
                name: node.name,
                fullPath: node.path,
                depth,
                count: countFiles(node),
            })
            if (!collapsed.has(node.path)) {
                rows.push(...flattenTree(node.children, collapsed, keyPrefix, depth + 1))
            }
        } else {
            rows.push({
                key: `${keyPrefix}${node.path}`,
                kind: 'file',
                name: node.name,
                fullPath: node.path,
                depth,
            })
        }
    }
    return rows
}

function countFiles(node: FileNode): number {
    let total = 0
    for (const child of node.children) {
        total += child.isDir ? countFiles(child) : 1
    }
    return total
}
