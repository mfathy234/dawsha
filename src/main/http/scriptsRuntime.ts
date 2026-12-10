/** This source is evaluated inside the VM. No function or object from Node enters that realm. */
export const SANDBOX_RUNTIME = String.raw`
(() => {
  const state = { tests: [], logs: [], queued: [], pending: 0, callbacks: new Map(), next: 0 };
  const input = __input;
  delete globalThis.__input;
  const print = value => typeof value === 'string' ? value : JSON.stringify(value);
  const fail = message => { throw new Error(message); };
  const same = (a,b) => JSON.stringify(a) === JSON.stringify(b);
  const expect = (value, negate = false, deep = false) => {
    let chain;
    const assert = (condition, message) => { if (Boolean(condition) === negate) fail(message); return chain; };
    const methods = {
      equal: other => assert(deep ? same(value,other) : value === other, 'Expected values to be equal'),
      equals: other => methods.equal(other), eq: other => methods.equal(other),
      eql: other => assert(same(value,other), 'Expected values to be deeply equal'),
      include: other => assert(typeof value === 'string' || Array.isArray(value) ? value.includes(other) : Object.entries(other).every(([k,v]) => same(value[k],v)), 'Expected value to include item'),
      contain: other => methods.include(other),
      property: function(key, other) { assert(value != null && key in Object(value) && (arguments.length < 2 || same(value[key],other)), 'Expected object property ' + key); return expect(value && value[key],negate,deep); },
      lengthOf: length => assert(value.length === length, 'Expected length ' + length),
      above: other => assert(value > other, 'Expected larger value'), below: other => assert(value < other, 'Expected smaller value'),
      least: other => assert(value >= other, 'Expected minimum ' + other), most: other => assert(value <= other, 'Expected maximum ' + other),
      within: (min,max) => assert(value >= min && value <= max, 'Expected value within range'),
      match: regexp => assert(regexp.test(value), 'Expected value to match'),
      oneOf: values => assert(values.includes(value), 'Expected value in list'),
      members: values => assert(Array.isArray(value) && value.length === values.length && values.every(v => value.some(item => same(item,v))), 'Expected array members'),
      a: name => assert(name === 'array' ? Array.isArray(value) : name === 'null' ? value === null : typeof value === name, 'Expected type ' + name),
      an: name => methods.a(name),
      throw: () => { let threw = false; try { value(); } catch { threw = true; } return assert(threw, 'Expected function to throw'); },
      status: code => assert(value.code === code || value.status === code, 'Expected response status ' + code)
    };
    chain = new Proxy(Object.create(null), { get: (_, key) => {
      if (key === 'not') return expect(value,!negate,deep);
      if (key === 'deep') return expect(value,negate,true);
      if (['to','be','been','is','that','which','and','has','have','with','at','of','same'].includes(key)) return chain;
      const assertions = { ok: Boolean(value), true: value === true, false: value === false, null: value === null, undefined: value === undefined, exist: value !== undefined && value !== null, empty: value != null && (value.length === 0 || typeof value === 'object' && Object.keys(value).length === 0) };
      if (key in assertions) return assert(assertions[key], 'Expected ' + String(key));
      if (key in methods) return methods[key];
      return undefined;
    }});
    return chain;
  };
  const store = values => ({ get: key => values[key], set: (key,value) => { values[key] = String(value); }, unset: key => { delete values[key]; }, has: key => key in values, clear: () => { for (const key of Object.keys(values)) delete values[key]; }, toObject: () => ({...values}) });
  const headerList = rows => ({ get: key => rows.find(row => row.key.toLowerCase() === key.toLowerCase())?.value, has: key => rows.some(row => row.key.toLowerCase() === key.toLowerCase()), add: row => rows.push({key:row.key,value:String(row.value),enabled:true}), upsert: row => { const old = rows.find(item => item.key.toLowerCase() === row.key.toLowerCase()); if (old) Object.assign(old,row); else rows.push({...row,enabled:true}); }, remove: key => { for (let i = rows.length - 1; i >= 0; i--) if (rows[i].key.toLowerCase() === key.toLowerCase()) rows.splice(i,1); }, all: () => rows.map(row => ({...row})), toObject: () => Object.fromEntries(rows.map(row => [row.key,row.value])), each: callback => rows.forEach(callback) });
  const request = {...input.request, headers: headerList(input.request.headers)};
  const asResponse = response => {
    const value = { code: response.status, status: response.statusText, responseTime: response.timing?.totalMs || 0, headers: headerList(response.headers || []), text: () => response.bodyText || '', json: () => JSON.parse(response.bodyText || ''), size: () => response.bodyBytes || 0 };
    value.to = { have: { status: code => { if (value.code !== code) fail('Expected response status ' + code); }, header: key => { if (!value.headers.has(key)) fail('Missing header ' + key); }, jsonBody: valueToMatch => { if (valueToMatch !== undefined && !same(value.json(),valueToMatch)) fail('Unexpected JSON body'); else value.json(); } } };
    return value;
  };
  const runTest = (name, callback) => {
    try {
      const value = callback();
      if (value && typeof value.then === 'function') { state.pending++; value.then(() => state.tests.push({name,passed:true}), error => state.tests.push({name,passed:false,error:String(error.message || error)})).finally(() => state.pending--); }
      else state.tests.push({name,passed:true});
    } catch (error) { state.tests.push({name,passed:false,error:String(error.message || error)}); }
  };
  const variables = store(input.variables);
  const data = input.iterationData || {};
  variables.unset = key => { if (Object.prototype.hasOwnProperty.call(data,key)) input.variables[key] = data[key]; else delete input.variables[key]; };
  variables.clear = () => { for (const key of Object.keys(input.variables)) delete input.variables[key]; Object.assign(input.variables,data); };
  const get = variables.get;
  variables.get = key => get(key) ?? input.environment[key] ?? input.collection[key] ?? input.globals[key];
  variables.replaceIn = text => String(text).replace(/\{\{\s*([^{}]+?)\s*\}\}/g, (all,key) => variables.get(key) ?? all);
  globalThis.pm = { expect, test: runTest, request, response: input.response ? asResponse(input.response) : undefined, variables, environment: store(input.environment), collectionVariables: store(input.collection), globals: store(input.globals), iterationData: Object.freeze({get:key=>data[key],has:key=>key in data,toObject:()=>({...data})}), info: { eventName: input.phase === 'pre' ? 'prerequest' : 'test', requestName: input.request.name, requestId: input.request.id, iteration: 0, iterationCount: 1 }, sendRequest: (value, callback) => {
    if (state.next >= 100) fail('Script request limit exceeded');
    const id = ++state.next;
    state.pending++;
    state.queued.push({id,value});
    return new Promise((resolve,reject) => state.callbacks.set(id,{callback,resolve,reject}));
  }};
  pm.test.skip = name => state.logs.push({level:'info',text:'Skipped test: ' + name,phase:input.phase});
  globalThis.console = Object.fromEntries(['log','info','warn','error'].map(level => [level,(...values) => { if (state.logs.length < 1000) state.logs.push({level,text:values.map(print).join(' ').slice(0,20000),phase:input.phase}); }]));
  globalThis.__drain = () => { const queue = state.queued.splice(0); return {queue,pending:state.pending}; };
  globalThis.__reply = (id,result) => {
    const item = state.callbacks.get(id);
    if (!item) return;
    state.callbacks.delete(id);
    const error = result.ok ? null : new Error(result.message);
    const response = result.ok ? asResponse(result.response) : undefined;
    try { if (item.callback) item.callback(error,response); if (error && !item.callback) item.reject(error); else item.resolve(response); }
    catch (error) { state.logs.push({level:'error',text:String(error.message || error),phase:input.phase}); item.resolve(undefined); }
    finally { state.pending--; }
  };
  globalThis.__result = () => ({ tests:state.tests, logs:state.logs, variables:input.variables, environment:input.environment, collection:input.collection, globals:input.globals, request:{...request,headers:input.request.headers} });
})();
`
