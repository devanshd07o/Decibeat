from playwright.sync_api import sync_playwright
import http.server,threading,functools
from pathlib import Path
class Handler(http.server.SimpleHTTPRequestHandler):
 def log_message(self,*args):pass
server=http.server.ThreadingHTTPServer(('127.0.0.1',0),functools.partial(Handler,directory="dist"))
threading.Thread(target=server.serve_forever,daemon=True).start()
out=Path('packaging/out/overnight')
out.mkdir(exist_ok=True)
with sync_playwright() as p:
 browser=p.chromium.launch(channel='chrome',headless=True)
 for ready in [False,True]:
  page=browser.new_page(viewport={'width':1440,'height':900},reduced_motion='reduce')
  page.add_init_script("""window.calls=[];window.testFail=false;Object.defineProperty(navigator,"clipboard",{value:{writeText:async s=>{window.copied=s}}})""")
  page.set_default_timeout(3000)
  page.on('pageerror',lambda e: print(str(e),e.stack[:310]))
  page.add_init_script("""const ready="""+str(ready).lower()+""";
  const providers='gemini groq openai xai anthropic openrouter cerebras mistral'.split(' ');
  const settings={activeMode:'dictate',languageMode:'hinglish_roman',hotkey:'Ctrl+Alt+Space',rawHotkey:'Ctrl+Alt+R',toggleLangHotkey:'Ctrl+Alt+L',cycleLangHotkey:'Ctrl+Alt+G',modeDictateHotkey:'Ctrl+Shift+1',modeActionHotkey:'Ctrl+Shift+2',modeControlHotkey:'Ctrl+Shift+3',modeResearchHotkey:'Ctrl+Shift+4',dictionary:['Decibeat','QCare','WebView2','TypeScript'],groqSttModel:'',primaryModel:'gemini-3.5-flash-lite',fallbackModel:'gemini-3.1-flash-lite',groqEnabled:true,groqModel:'openai/gpt-oss-20b',groqFallbackModel:'openai/gpt-oss-120b',actionTemplates:[],activeActionTemplate:'',preferredCodingLang:'',autoPaste:true,overlayEnabled:true,handleStyle:'bump',handleEdge:'top',petSize:76,transitionStyle:'off',onboardingCompleted:ready};
  const history=['Kal 10 baje meeting hai. Please latest design share kar dena.','मैंने ड्राफ़्ट देख लिया है। अब हम इसे भेज सकते हैं।','Can we move the design review to Friday?'].map((s,i)=>({id:3-i,mode:'dictate',timestampMs:Date.now()-i*3600000,durationMs:5000,latencyMs:1200,modelUsed:settings.primaryModel,languageLabel:['Hinglish','Hindi','English'][i],targetApp:['WhatsApp','Notepad','Outlook'][i],styleName:'',rawText:s,refinedText:s,pasted:true,dismissed:false}));
  history.push({...history[0],id:17,mode:'action',refinedText:'Thanks for the update. I can join at four.',rawText:'original input'});
  history.push({...history[0],id:18,dismissed:true,refinedText:'excluded'});
  const data=window.fixture={capabilities:{hasSpeech:true,hasLlm:true,actionModeReady:true,noteAiReady:true},settings,appName:'Decibeat',version:'0.5.8',os:'windows',arch:'x86_64',availableHotkeys:[settings.hotkey,settings.rawHotkey,'F9'],hotkeyConflicts:ready?['F9']:[],availableGeminiModels:[settings.primaryModel,settings.fallbackModel],availableGroqModels:[settings.groqModel],availableSpeechModels:[],catalog:Object.fromEntries(providers.map(s=>[s,[]])),vault:Object.fromEntries(providers.map(s=>[s,{configured:ready&&['gemini','groq'].includes(s),keyCount:ready?1:0,environmentFallback:s==='gemini',source:ready?'vault':'none'}])),workspace:{history:ready?history:[],snippets:[{id:1,trigger:'/thanks',expansion:'Thanks for the update. I’ll review it today.'},{id:2,trigger:'/meet',expansion:'Are you free for a quick call tomorrow morning?'}],styles:['Chat','Email','Code'].map((name,id)=>({id,name,enabled:true,instruction:'',appKeywords:name})),notes:ready?[{id:34,title:'Example note',body:'Review the agenda',tags:[],timestampMs:Date.now(),pinned:false}]:[],controlLog:[],customApps:[],stats:{totalSessions:3,totalWords:30,estimatedMinutesSaved:1},pets:{xp:120,days:[],selected:0,until:[]}},status:{phase:'idle',recordingElapsedMs:0,audioLevel:0}};
  if(location.search){const [on,source]=location.search.slice(1).split('-');settings.groqEnabled=on==='1';data.vault.groq.source=source;data.vault.groq.configured=source!=='none'}
  window.__TAURI_INTERNALS__={metadata:{currentWindow:{label:'main'},currentWebview:{label:'main'}},transformCallback:()=>1,unregisterCallback:()=>{},invoke:async (c,a)=>{calls.push(c);
    if(c==='recent_control_drafts') return window.forgot?{drafts:[],suggestion:null}:{drafts:['Prototype review on Friday.','Please join the prototype review on Friday at 4:30 PM.'],suggestion:'Restore 4:30 PM?'};
    if(c==='forget_control_memory'){window.forgot=true;return true;}
    if(c==='get_hotkey_conflicts')return [];
    if(c==='search_installed_apps')return a.query==='calc'?[{name:'Calculator',target:'calc.exe',source:'Windows'}]:[];
    if(c==='delete_note'){if(a.id!==34)throw Error('wrong id');return {...data.workspace,notes:[]}}
    if(c==='get_key_status')return structuredClone(data.vault);if(c==='auth_sign_in')return testFail?Promise.reject('Sign-in failed.'):new Promise(r=>window.done=r);if(c==='auth_sign_out')return {signedIn:false};if(c==='save_settings')return a.settings;return c==='save_api_keys'?{...data.vault,gemini:{configured:true,keyCount:1,previews:[],source:'vault'}}:c==='save_settings'?settings:c==='get_bootstrap'?data:c==='get_settings'?settings:false}};
  window.__TAURI_EVENT_PLUGIN_INTERNALS__={unregisterListener:()=>{}};
  """)
  page.goto('http://127.0.0.1:'+str(server.server_port))
  page.wait_for_timeout(600)
  print(page.locator('body').inner_text()[:130])
  def capture(name):
   page.wait_for_timeout(250)
   page.screenshot(path=out/(name+'.png'))
  if not ready:
   capture('05-setup')
   for term in ['Google AI Studio','Windows Credential Manager','billing','audio and text']:
    assert term in page.locator('.voice-connect').inner_text()
   for width in [380,1160,1440]:
    page.set_viewport_size({'width':width,'height':500 if width==380 else 740})
    page.get_by_text('Hindi',exact=True).click()
    assert 'मीटिंग' in page.locator('.sample-result').inner_text()
    assert page.locator('.setup-gate-scroll').evaluate('e=>e.scrollWidth<=e.clientWidth')
    page.get_by_text('English',exact=True).click()
   page.get_by_text('Privacy policy').click()
   page.get_by_text('← Back to setup').click()
   page.get_by_text('Continue to Desk',exact=False).click()
   page.locator('.desk-key').wait_for()
   assert page.locator('.shell-scroll').evaluate('e=>e.inert')
   capture('07-desk-key')
   page.get_by_text('Privacy policy',exact=True).click()
   page.get_by_text('← Back to Desk').click()
   page.locator('.desk-key').wait_for()
   page.locator('#voice-key').fill('sample-for-ui-only')
   page.get_by_role('button',name='Connect Gemini').click()
   page.locator('.desk-key').wait_for(state='hidden')
   assert not page.locator('.shell-scroll').evaluate('e=>e.inert')
   page.wait_for_timeout(300)
   print('Settings',page.locator('body').inner_text()[:135])
  else:
   page.get_by_text('Windows couldn’t register F9',exact=False).wait_for()
   page.get_by_text('Change shortcuts',exact=True).click()
   shortcut=page.get_by_label('Start or stop recording',exact=True)
   assert shortcut.input_value()=='Ctrl+Alt+Space'
   assert shortcut.locator('option[value="Ctrl+Alt+R"]').is_disabled()
   shortcut.select_option('F9')
   page.get_by_text('Windows couldn’t register F9',exact=False).wait_for(state='hidden')
   shortcut.select_option('Ctrl+Alt+Space')
   page.get_by_role('button',name='Desk',exact=True).first.click()
   capture('01-desk')
   page.get_by_role('button',name='Settings',exact=True).first.click()
   for name in ['Gemini','Groq']:
    page.get_by_text('Manage '+name+' key',exact=True).click()
    assert page.get_by_label(name+' API key',exact=True).input_value()==''
    assert page.get_by_text('1 '+name+' key saved',exact=False).count()==1
   assert 'GEMINI_API_KEY' in page.locator('body').inner_text()
   page.get_by_text('Remove Gemini key',exact=True).click()
   page.get_by_text('Confirm removal',exact=True).wait_for()
   page.get_by_text('Cancel',exact=True).click()
   assert not page.evaluate("calls.includes('clear_api_keys')")
   page.get_by_text('Refresh key status',exact=True).click()
   page.get_by_text('Key status refreshed',exact=True).wait_for()
   page.get_by_text('Manage Gemini key',exact=True).click()
   page.get_by_text('Manage Groq key',exact=True).click()
   capture('saved-keys')
   page.set_viewport_size({'width':380,'height':500})
   page.locator(".sidebar--collapsed").wait_for(state="attached")
   page.get_by_text("Remove Gemini key",exact=True).scroll_into_view_if_needed()
   assert page.locator('.shell-scroll').evaluate('e=>e.scrollWidth<=e.clientWidth')
   capture('keys-small')
   page.set_viewport_size({'width':1440,'height':900})
   page.locator(".sidebar--open").wait_for(state="attached")
   page.evaluate("fixture.vault.gemini.source='env'")
   page.get_by_text('Refresh key status',exact=True).click()
   page.get_by_text('Remove Gemini key',exact=True).wait_for(state='hidden')
   assert 'Windows Environment Variables' in page.locator('body').inner_text()
   page.evaluate("fixture.vault.gemini.source='vault'")
   page.get_by_text('Refresh key status',exact=True).click()
   page.get_by_text('Remove Gemini key',exact=True).wait_for()
   page.get_by_role('button',name='General',exact=True).click()
   assert page.get_by_label('Start or stop recording',exact=True).input_value()=='Ctrl+Alt+Space'
   assert 'Now using Dictate' in page.locator('.settings-list').inner_text()
   capture('general-shortcut')
   print('PASS shortcut conflict alert, disabled duplicates, synced General')
   print('PASS saved key labels and empty replacement inputs')
   for label,name in [('Saved Phrases','02-phrases'),('Dictionary','03-dictionary'),('Shortcuts','04-shortcuts'),('Help and reports','06-help')]:
    page.get_by_role('button',name=label,exact=True).first.click()
    capture(name)
   page.get_by_role('button',name='Control',exact=True).click()
   capture('control')
   for width,height in [(1160,740),(380,500),(1920,880)]:
    page.set_viewport_size({'width':width,'height':height})
    page.locator('.cm-monitor').wait_for(state='visible')
    assert page.locator('.cm-rig').evaluate("e=>getComputedStyle(e).animationName==='none'")
    assert page.locator('.control-back').evaluate("e=>{const r=e.getBoundingClientRect();return e.contains(document.elementFromPoint(r.x+r.width/2,r.y+r.height/2))}")
    assert page.locator('.google-access').bounding_box()['y'] < height
    assert 'Open Calculator' in page.locator('.control-example').inner_text()
    assert page.locator('.control-disclosure').evaluate("e=>parseFloat(getComputedStyle(e).fontSize)>=14")
    assert page.locator('.google-access').evaluate("e=>getComputedStyle(e).color==='rgb(255, 255, 255)'")
    if width==1160: capture('control-desktop')
   page.set_viewport_size({'width':1440,'height':900})
   light = page.locator('.control-illustration')
   assert light.evaluate("e=>getComputedStyle(e,'::before').animationName==='none'")
   page.emulate_media(reduced_motion="no-preference")
   assert page.locator('.cm-rig').evaluate("e=>getComputedStyle(e).animationName==='cm-float'")
   assert light.evaluate("e=>getComputedStyle(e,'::before').animationName==='control-light'")
   assert light.evaluate("""async e=>{
     const animation = e.getAnimations({subtree:true}).find(a=>a.animationName==='control-light');
     animation.pause();
     animation.currentTime = 0;
     const first = getComputedStyle(e,'::before').transform;
     animation.currentTime = 8100;
     return getComputedStyle(e,'::before').transform !== first;
   }""")
   capture('control-moving-light')
   page.emulate_media(reduced_motion="reduce")
   print('PASS control layout, animated light, and reduced motion')
   page.get_by_text('Continue with Google',exact=True).wait_for()
   assert page.get_by_text('Passphrase',exact=True).count()==0
   btn=lambda name:page.get_by_role('button',name=name,exact=True).first
   def small(name):
    page.set_viewport_size({'width':380,'height':500})
    page.locator(".sidebar--collapsed").wait_for(state="attached")
    capture(name)
    assert page.evaluate('document.documentElement.scrollWidth<=380')
    assert page.locator('.shell-scroll').evaluate('e=>e.scrollWidth<=e.clientWidth')
    page.set_viewport_size({'width':1440,'height':900})
   small('control-small')
   btn('Continue with Google').click()
   saves_before = page.evaluate("calls.filter(c=>c==='save_settings').length")
   page.evaluate("done({signedIn:true,displayName:'Sample User',email:'sample@example.invalid'})")
   page.locator('.control-account').wait_for()
   assert page.locator('.control-account').inner_text().find('sample@example.invalid')>=0
   assert saves_before == page.evaluate("calls.filter(c=>c==='save_settings').length")
   page.locator('#control-find-app').fill('missing')
   btn('Find apps').click()
   page.get_by_text('No app found',exact=False).wait_for()
   page.locator('#control-find-app').fill('calc')
   btn('Find apps').click()
   page.get_by_text('Calculator',exact=True).wait_for()
   capture('control-signed-in')
   page.locator('.control-writing summary').click()
   page.get_by_text('Latest draft',exact=True).wait_for()
   assert page.locator('.control-memory-item').count()==2
   assert page.locator('.control-edit-tip strong').inner_text()=='Restore 4:30 PM?'
   btn('Copy draft').click()
   assert page.evaluate("copied==='Prototype review on Friday.'")
   capture('control-memory')
   small('control-memory-small')
   btn('Clear Control memory').click()
   page.get_by_text('Control memory cleared.').wait_for()
   assert page.locator('.control-memory-item').count()==0
   assert page.locator('.control-edit-tip').count()==0
   print('PASS Control memory, latest and previous drafts, copy and clear')
   small('account-small')
   btn('Sign out').click()
   page.get_by_role('dialog').wait_for()
   capture('account')
   page.keyboard.press("Escape")
   page.get_by_role('dialog').wait_for(state="hidden")
   btn("Desk").click()
   btn("Google account and sign out").click()
   page.get_by_role('dialog').get_by_role('button',name="Sign out",exact=True).click()
   page.locator('.tb-account').wait_for(state='hidden')
   assert "sample@example.invalid" not in page.locator('body').inner_text()
   assert page.evaluate("calls.filter(c=>c==='auth_sign_out').length===1")
   btn('Control').click()
   btn('Continue with Google').wait_for()
   print('PASS account, Escape, sign out from Desk and Control locked')
   btn('Continue with Google').click()
   btn('Cancel').click()
   assert page.evaluate("calls.filter(c=>c==='auth_sign_out').length===2")
   page.evaluate('done({signedIn:true})')
   btn('Continue with Google').wait_for()
   page.evaluate('testFail=true')
   btn('Continue with Google').click()
   page.get_by_text('Sign-in failed.',exact=True).wait_for()
   page.evaluate('testFail=false')
   btn('Continue with Google').click()
   page.locator('.control-back').click()
   page.evaluate('done({signedIn:true})')
   btn('Control').click()
   btn('Continue with Google').wait_for()
   page.keyboard.press("Escape")
   btn('History').click()
   btn('Expand').click()
   small('history-small')
   capture('history')
   page.get_by_role("searchbox").first.fill("Friday")
   with page.expect_download() as dl: btn("Save as file").click()
   md=dl.value.path().read_text(encoding='utf8')
   assert "excluded" not in md and "original input" not in md and "Thanks for the update" in md
   btn('AI Action').click()
   btn("Copy reply").click()
   assert page.evaluate('copied.startsWith("Thanks")')
   capture('action')
   btn("Quick Notes").click()
   page.get_by_text('Expires ',exact=False).first.wait_for()
   capture('notes')
   btn('Delete').click()
   assert not page.evaluate("calls.includes('delete_note')")
   page.keyboard.press('Escape')
   page.get_by_role('dialog').wait_for(state='hidden')
   btn('Delete').click()
   page.get_by_role('dialog').get_by_text('Cancel').click()
   assert not page.evaluate("calls.includes('delete_note')")
   btn('Delete').click()
   small('note-confirm-small')
   capture('note-confirm')
   btn('Delete note').click()
   page.get_by_text('Example note',exact=True).first.wait_for(state='hidden')
   assert page.evaluate("calls.filter(c=>c==='delete_note').length===1")
   print('PASS notes expiry, Escape, cancel and confirmed delete')
   btn("Desk").click()
   page.wait_for_timeout(2900)
   small("desk-small")
   btn("Start Dictation").wait_for()
   assert page.evaluate("!calls.includes('toggle_dictation')")
   print('PASS Back, Cancel, failure, stale response, Escape, export, Copy and mode navigation')
   for enabled,source in [(False,'vault'),(True,'env'),(True,'none'),(True,'vault')]:
    page.goto('http://127.0.0.1:'+str(server.server_port)+'/?'+str(int(enabled))+'-'+source)
    print("Ask",enabled,source)
    btn("Help and reports").click()
    page.locator('.help-fix').first.wait_for()
    assert page.locator('.ask-panel').count()==int(enabled and source=='vault')
    page.locator('.help-fix summary').first.click()
    btn('Desk').click()
   print("PASS Ask visibility matrix, offline Quick fixes")
 browser.close()
