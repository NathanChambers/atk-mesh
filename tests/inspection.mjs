import test from 'node:test';
import assert from 'node:assert/strict';
import { edgeIssues } from '../web/renderer.js';
import { selectionMetrics } from '../web/inspection.js';

test('selection measures posed dimensions and sums material groups', () => {
    const viewer = {
        groups: [{object:'a',count:3},{object:'b',count:6},{object:'a',count:3}],
        mesh: { objects: { a: { vertices: [1, 2] } } },
        posedVertices: { 1: [0,0,0], 2: [.1,.2,.3] }
    };
    assert.deepEqual(selectionMetrics(viewer, new Set(['a'])), { size: [100,200,300], triangles: 2, percent: 50 });
});

test('diagnostics follow the unique line buffer and distinguish boundary from overused edges', () => {
    const owners = new Map([['1','a']]);
    const issues = edgeIssues([[1,2,3],[2,1,4],[1,2,5]], owners);
    assert.deepEqual(issues[0], { first: 0, object: 'a', count: 3 });
    assert.equal(issues.filter(edge => edge.count === 1).length, 6);
    assert.deepEqual(edgeIssues([[1,2,3],[2,1,4],[3,2,4],[1,3,4]], owners), []);
});
